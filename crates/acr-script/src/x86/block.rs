//! Blocks: runs of instructions in a form that executes quickly.
//!
//! The AI DLLs run up to a few hundred thousand instructions a tick, and nearly all of them
//! are a few plain 32-bit forms (`mov` with a stack slot, `cmp`, `jcc`, `push`, `call`). A
//! [`BlockCache`] translates each run of code once into [`Fast`] operations with resolved operands;
//! every other instruction stays as a decoded [`Insn`] and goes through [`Cpu::execute`]. A block
//! follows the likely way: into called functions and back again, along jumps, and past
//! conditional branches, which leave it when they are taken (debug builds call `__chkesp`, three
//! instructions, after every API call). Flags are kept as the last operation and its
//! operands ([`Lazy`]) and worked out only when an instruction reads them.
//!
//! The results are exactly those of executing the instructions one by one (the tests compare
//! both on random code); only the instruction limit is checked per block.

use super::decode::{Alu, Cond, Mem, Op, Operand, Size, reg};
use super::flags::{AF, CF, OF, PF, SF, STATUS, ZF};
use super::{Cpu, Exception, Insn, parity};
use crate::memory::Memory;

/// Longest block in instructions.
const MAX_BLOCK: usize = 64;

/// "No register" in [`Ea::index`] and [`Ea::base`].
const NONE: u8 = 8;

/// A resolved memory operand (no `fs:`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ea {
    base: u8,
    index: u8,
    scale: u8,
    disp: u32,
}

impl Ea {
    fn new(m: &Mem) -> Option<Self> {
        (!m.fs).then(|| Self {
            base: m.base.unwrap_or(NONE),
            index: m.index.unwrap_or(NONE),
            scale: m.scale,
            disp: m.disp,
        })
    }

    #[inline(always)]
    fn addr(self, regs: &[u32; 8]) -> u32 {
        let r = |i: u8| regs.get(usize::from(i)).copied().unwrap_or(0);
        self.disp.wrapping_add(r(self.base)).wrapping_add(r(self.index).wrapping_mul(u32::from(self.scale)))
    }
}

/// The operations whose flags are kept lazily (32 bits).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Arith {
    Add,
    And,
    Sub,
    Xor,
    Or,
    /// `sub` without a result.
    Cmp,
    /// `and` without a result.
    Test,
}

impl Arith {
    fn new(op: Alu) -> Option<Self> {
        Some(match op {
            Alu::Add => Self::Add,
            Alu::And => Self::And,
            Alu::Sub => Self::Sub,
            Alu::Xor => Self::Xor,
            Alu::Or => Self::Or,
            Alu::Cmp => Self::Cmp,
            // They read the carry.
            Alu::Adc | Alu::Sbb => return None,
        })
    }

    fn stores(self) -> bool {
        !matches!(self, Self::Cmp | Self::Test)
    }
}

/// One operation of a block. Register numbers are 32-bit registers unless noted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fast {
    MovRegReg {
        d: u8,
        s: u8,
    },
    MovRegImm {
        d: u8,
        v: u32,
    },
    /// `mov r32, [base + disp]`, the most common instruction of all.
    LoadBase {
        d: u8,
        base: u8,
        disp: u32,
    },
    Load {
        d: u8,
        ea: Ea,
    },
    /// `mov r16, [ea]`
    Load16 {
        d: u8,
        ea: Ea,
    },
    /// `mov [base + disp], r32`
    StoreBase {
        base: u8,
        s: u8,
        disp: u32,
    },
    Store {
        s: u8,
        ea: Ea,
    },
    /// `mov [ea], r16`
    Store16 {
        s: u8,
        ea: Ea,
    },
    StoreImm {
        ea: Ea,
        v: u32,
    },
    Lea {
        d: u8,
        ea: Ea,
    },
    PushReg {
        s: u8,
    },
    PushImm {
        v: u32,
    },
    PopReg {
        d: u8,
    },
    ArithRegReg {
        op: Arith,
        d: u8,
        s: u8,
    },
    ArithRegImm {
        op: Arith,
        d: u8,
        v: u32,
    },
    ArithRegMem {
        op: Arith,
        d: u8,
        ea: Ea,
    },
    /// `cmp [ea], imm` or `test [ea], imm`
    CheckMemImm {
        op: Arith,
        ea: Ea,
        v: u32,
    },
    /// Leaves the block if the condition holds.
    Jcc {
        c: Cond,
        target: u32,
    },
    /// The last operation of a block, going on at `target`.
    Jmp {
        target: u32,
    },
    /// A jump the block follows.
    Follow,
    /// The last operation of a block; `next` is the address behind it.
    Call {
        target: u32,
        next: u32,
    },
    /// A call the block follows.
    FollowCall {
        next: u32,
    },
    /// `call [ea]`: the imports.
    CallMem {
        ea: Ea,
        next: u32,
    },
    Ret {
        extra: u32,
    },
    /// The return of a [`Fast::FollowCall`]: leaves the block unless it leads to `to`.
    FollowRet {
        extra: u32,
        to: u32,
    },
    /// Anything else: [`Cpu::execute`] on this entry of [`BlockCache::insns`].
    Slow {
        insn: u32,
    },
}

impl Fast {
    /// The fast form of `i` at `at`, if it has one.
    fn new(i: &Insn, at: u32) -> Option<Self> {
        let next = at.wrapping_add(u32::from(i.len));
        if i.size == Size::Word {
            return match (i.op, i.dst, i.src) {
                (Op::Mov, Operand::Reg(d), Operand::Mem(m)) => Ea::new(&m).map(|ea| Self::Load16 { d, ea }),
                (Op::Mov, Operand::Mem(m), Operand::Reg(s)) => Ea::new(&m).map(|ea| Self::Store16 { s, ea }),
                _ => None,
            };
        }
        if i.size != Size::Dword {
            return None;
        }
        // A base register alone, for the shorter forms.
        let base_only = |ea: Ea| (ea.base < NONE && ea.index == NONE).then_some((ea.base, ea.disp));
        Some(match (i.op, i.dst, i.src) {
            (Op::Mov, Operand::Reg(d), Operand::Reg(s)) => Self::MovRegReg { d, s },
            (Op::Mov, Operand::Reg(d), Operand::Imm(v)) => Self::MovRegImm { d, v },
            (Op::Mov, Operand::Reg(d), Operand::Mem(m)) => {
                let ea = Ea::new(&m)?;
                match base_only(ea) {
                    Some((base, disp)) => Self::LoadBase { d, base, disp },
                    None => Self::Load { d, ea },
                }
            }
            (Op::Mov, Operand::Mem(m), Operand::Reg(s)) => {
                let ea = Ea::new(&m)?;
                match base_only(ea) {
                    Some((base, disp)) => Self::StoreBase { base, s, disp },
                    None => Self::Store { s, ea },
                }
            }
            (Op::Mov, Operand::Mem(m), Operand::Imm(v)) => Self::StoreImm { ea: Ea::new(&m)?, v },
            (Op::Lea, Operand::Reg(d), Operand::Mem(m)) => Self::Lea { d, ea: Ea::new(&m)? },
            (Op::Push, _, Operand::Reg(s)) => Self::PushReg { s },
            (Op::Push, _, Operand::Imm(v)) => Self::PushImm { v },
            (Op::Pop, Operand::Reg(d), _) => Self::PopReg { d },
            (Op::Alu(op), Operand::Reg(d), Operand::Reg(s)) => Self::ArithRegReg { op: Arith::new(op)?, d, s },
            (Op::Alu(op), Operand::Reg(d), Operand::Imm(v)) => Self::ArithRegImm { op: Arith::new(op)?, d, v },
            (Op::Alu(op), Operand::Reg(d), Operand::Mem(m)) => {
                Self::ArithRegMem { op: Arith::new(op)?, d, ea: Ea::new(&m)? }
            }
            (Op::Alu(Alu::Cmp), Operand::Mem(m), Operand::Imm(v)) => {
                Self::CheckMemImm { op: Arith::Cmp, ea: Ea::new(&m)?, v }
            }
            (Op::Test, Operand::Reg(d), Operand::Reg(s)) => Self::ArithRegReg { op: Arith::Test, d, s },
            (Op::Test, Operand::Reg(d), Operand::Imm(v)) => Self::ArithRegImm { op: Arith::Test, d, v },
            (Op::Test, Operand::Mem(m), Operand::Imm(v)) => Self::CheckMemImm { op: Arith::Test, ea: Ea::new(&m)?, v },
            (Op::Jcc(c), _, Operand::Imm(target)) => Self::Jcc { c, target },
            (Op::Jmp, _, Operand::Imm(target)) => Self::Jmp { target },
            (Op::Call, _, Operand::Imm(target)) => Self::Call { target, next },
            (Op::Call, _, Operand::Mem(m)) => Self::CallMem { ea: Ea::new(&m)?, next },
            (Op::Ret, _, Operand::Imm(extra)) => Self::Ret { extra },
            _ => return None,
        })
    }
}

/// How a block goes on after an operation.
enum Flow {
    Next,
    /// Out of the block; `eip` is set.
    Leave,
    Fail(Exception),
}

/// True if execution may continue somewhere else than behind the instruction (a conditional jump
/// with a fast form aside, which leaves the block by itself).
fn branches(op: Op) -> bool {
    matches!(
        op,
        Op::Jcc(_) | Op::Jmp | Op::Call | Op::Ret | Op::Loop | Op::Loope | Op::Loopne | Op::Jecxz | Op::Int3 | Op::Hlt
    )
}

/// The arithmetic flags of the last operation, not worked out yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lazy {
    kind: LazyKind,
    a: u32,
    b: u32,
    r: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LazyKind {
    /// `Cpu::eflags` is up to date.
    None,
    Add,
    Sub,
    Logic,
}

impl Lazy {
    pub const NONE: Self = Self { kind: LazyKind::None, a: 0, b: 0, r: 0 };

    /// Works the pending flags out into `eflags`.
    pub fn settle(&mut self, eflags: &mut u32) {
        let Self { kind, a, b, r } = *self;
        let (carry, overflow, aux) = match kind {
            LazyKind::None => return,
            LazyKind::Add => (r < a, (a ^ r) & (b ^ r) & SIGN != 0, (a ^ b ^ r) & 0x10 != 0),
            LazyKind::Sub => (a < b, (a ^ b) & (a ^ r) & SIGN != 0, (a ^ b ^ r) & 0x10 != 0),
            LazyKind::Logic => (false, false, false),
        };
        let bit = |on: bool, f: u32| if on { f } else { 0 };
        *eflags = (*eflags & !STATUS)
            | bit(carry, CF)
            | bit(parity(r), PF)
            | bit(aux, AF)
            | bit(r == 0, ZF)
            | bit(r & SIGN != 0, SF)
            | bit(overflow, OF);
        self.kind = LazyKind::None;
    }

    /// A condition code on the pending flags.
    #[inline(always)]
    fn cond(&mut self, cpu: &mut Cpu, c: Cond) -> bool {
        let (a, b, r) = (self.a, self.b, self.r);
        let yes = match (self.kind, c.0 >> 1) {
            (LazyKind::Sub | LazyKind::Logic, 2) => r == 0,
            (LazyKind::Sub, 1) => a < b,
            (LazyKind::Sub, 3) => a <= b,
            (LazyKind::Sub, 6) => (a as i32) < b as i32,
            (LazyKind::Sub, 7) => a as i32 <= b as i32,
            (LazyKind::Logic, 6) => (r as i32) < 0,
            (LazyKind::Logic, 7) => r as i32 <= 0,
            _ => {
                self.settle(&mut cpu.eflags);
                return cpu.cond(c);
            }
        };
        yes ^ (c.0 & 1 != 0)
    }
}

const SIGN: u32 = 1 << 31;

/// Where a block's operations are in the cache.
#[derive(Debug, Clone, Copy)]
struct Block {
    start: u32,
    len: u32,
    /// Where a block that does not end with a branch goes on.
    next: u32,
}

/// The translated blocks of one code range.
#[derive(Debug, Clone)]
pub struct BlockCache {
    base: u32,
    /// `slot[addr - base]`: 0 = no block starts there yet, else its index + 1 in `blocks`.
    slot: Vec<u32>,
    blocks: Vec<Block>,
    ops: Vec<Fast>,
    /// The address of each operation.
    at: Vec<u32>,
    /// The instructions of [`Fast::Slow`].
    insns: Vec<Insn>,
}

impl BlockCache {
    /// A cache for the code in `base..base + size`.
    pub fn new(base: u32, size: u32) -> Self {
        Self {
            base,
            slot: vec![0; size as usize],
            blocks: Vec::new(),
            ops: Vec::new(),
            at: Vec::new(),
            insns: Vec::new(),
        }
    }

    /// The block at `eip`, translated with `decode` at the first use. `None` if `eip` is
    /// outside the range or no instruction can be decoded there.
    #[inline]
    fn find(&mut self, eip: u32, decode: impl FnMut(u32) -> Option<Insn>) -> Option<Block> {
        match self.slot.get(eip.wrapping_sub(self.base) as usize)? {
            0 => self.translate(eip, decode),
            &s => Some(self.blocks[s as usize - 1]),
        }
    }

    #[cold]
    fn translate(&mut self, eip: u32, mut decode: impl FnMut(u32) -> Option<Insn>) -> Option<Block> {
        let start = self.ops.len();
        let mut at = eip;
        // Where the calls followed so far return to.
        let mut returns = Vec::new();
        let (base, size) = (self.base, self.slot.len());
        let inside = |at: u32| (at.wrapping_sub(base) as usize) < size;
        let mut ended = false;
        while !ended
            && self.ops.len() - start < MAX_BLOCK
            && inside(at)
            && let Some(insn) = decode(at)
        {
            let mut next = at.wrapping_add(u32::from(insn.len));
            let op = match Fast::new(&insn, at) {
                Some(op @ Fast::Jcc { .. }) => op,
                // Jumps back are loops: following one would only unroll it.
                Some(Fast::Jmp { target }) if target > at && inside(target) => {
                    next = target;
                    Fast::Follow
                }
                Some(Fast::Call { target, next: back }) if inside(target) => {
                    returns.push(back);
                    next = target;
                    Fast::FollowCall { next: back }
                }
                Some(Fast::Ret { extra }) if let Some(to) = returns.pop() => {
                    next = to;
                    Fast::FollowRet { extra, to }
                }
                fast => {
                    ended = branches(insn.op);
                    fast.unwrap_or_else(|| {
                        self.insns.push(insn);
                        Fast::Slow { insn: self.insns.len() as u32 - 1 }
                    })
                }
            };
            self.ops.push(op);
            self.at.push(at);
            at = next;
        }
        if self.ops.len() == start {
            return None;
        }
        let block = Block { start: start as u32, len: (self.ops.len() - start) as u32, next: at };
        self.blocks.push(block);
        self.slot[eip.wrapping_sub(self.base) as usize] = self.blocks.len() as u32;
        Some(block)
    }

    /// Runs the block at `cpu.eip` and leaves `eip` where execution goes on; `steps` counts
    /// the instructions. `None` if there is no block: nothing has happened then, and the
    /// caller has to execute the instruction itself.
    ///
    /// On an exception `eip` points at the instruction that raised it and the flags are
    /// settled.
    #[inline]
    pub fn run(
        &mut self,
        cpu: &mut Cpu,
        mem: &mut Memory,
        lazy: &mut Lazy,
        steps: &mut u64,
        mut decode: impl FnMut(&Memory, u32) -> Option<Insn>,
    ) -> Option<Result<(), Exception>> {
        let block = self.find(cpu.eip, |at| decode(mem, at))?;
        let range = block.start as usize..(block.start + block.len) as usize;
        let at = &self.at[range.clone()];
        for (n, op) in self.ops[range].iter().enumerate() {
            match op.run(cpu, mem, lazy, &self.insns, || at[n]) {
                Flow::Next => {}
                Flow::Leave => {
                    *steps += n as u64 + 1;
                    return Some(Ok(()));
                }
                Flow::Fail(e) => {
                    cpu.eip = at[n];
                    lazy.settle(&mut cpu.eflags);
                    *steps += n as u64;
                    return Some(Err(e));
                }
            }
        }
        cpu.eip = block.next;
        *steps += u64::from(block.len);
        Some(Ok(()))
    }
}

/// The value, or out of [`Fast::run`] with the fault.
macro_rules! ok {
    ($access:expr) => {
        match $access {
            Ok(v) => v,
            Err(e) => return Flow::Fail(e.into()),
        }
    };
}

impl Fast {
    /// Executes the operation; `at` gives its address. `eip` changes only with [`Flow::Leave`].
    #[inline(always)]
    fn run(self, cpu: &mut Cpu, mem: &mut Memory, lazy: &mut Lazy, insns: &[Insn], at: impl FnOnce() -> u32) -> Flow {
        // Register numbers come from three-bit fields; the mask only drops the bounds check.
        let i = |r: u8| usize::from(r & 7);
        const ESP: usize = reg::ESP as usize;
        match self {
            Self::MovRegReg { d, s } => cpu.regs[i(d)] = cpu.regs[i(s)],
            Self::MovRegImm { d, v } => cpu.regs[i(d)] = v,
            Self::LoadBase { d, base, disp } => {
                cpu.regs[i(d)] = ok!(mem.read_u32(cpu.regs[i(base)].wrapping_add(disp)))
            }
            Self::Load { d, ea } => cpu.regs[i(d)] = ok!(mem.read_u32(ea.addr(&cpu.regs))),
            Self::Load16 { d, ea } => {
                let v = ok!(mem.read_u16(ea.addr(&cpu.regs)));
                let slot = &mut cpu.regs[i(d)];
                *slot = (*slot & 0xFFFF_0000) | u32::from(v);
            }
            Self::StoreBase { base, s, disp } => {
                ok!(mem.write_u32(cpu.regs[i(base)].wrapping_add(disp), cpu.regs[i(s)]))
            }
            Self::Store { s, ea } => ok!(mem.write_u32(ea.addr(&cpu.regs), cpu.regs[i(s)])),
            Self::Store16 { s, ea } => ok!(mem.write_u16(ea.addr(&cpu.regs), cpu.regs[i(s)] as u16)),
            Self::StoreImm { ea, v } => ok!(mem.write_u32(ea.addr(&cpu.regs), v)),
            Self::Lea { d, ea } => cpu.regs[i(d)] = ea.addr(&cpu.regs),
            Self::PushReg { s } => ok!(push(cpu, mem, cpu.regs[i(s)])),
            Self::PushImm { v } => ok!(push(cpu, mem, v)),
            Self::PopReg { d } => {
                let v = ok!(mem.read_u32(cpu.regs[ESP]));
                cpu.regs[ESP] = cpu.regs[ESP].wrapping_add(4);
                cpu.regs[i(d)] = v;
            }
            Self::ArithRegReg { op, d, s } => arith(cpu, lazy, op, d, cpu.regs[i(s)]),
            Self::ArithRegImm { op, d, v } => arith(cpu, lazy, op, d, v),
            Self::ArithRegMem { op, d, ea } => {
                let v = ok!(mem.read_u32(ea.addr(&cpu.regs)));
                arith(cpu, lazy, op, d, v);
            }
            Self::CheckMemImm { op, ea, v } => {
                let a = ok!(mem.read_u32(ea.addr(&cpu.regs)));
                *lazy = if op == Arith::Cmp {
                    Lazy { kind: LazyKind::Sub, a, b: v, r: a.wrapping_sub(v) }
                } else {
                    Lazy { kind: LazyKind::Logic, a, b: v, r: a & v }
                };
            }
            Self::Jcc { c, target } => {
                if lazy.cond(cpu, c) {
                    cpu.eip = target;
                    return Flow::Leave;
                }
            }
            Self::Follow => {}
            Self::FollowCall { next } => ok!(push(cpu, mem, next)),
            Self::FollowRet { extra, to } => {
                let back = ok!(mem.read_u32(cpu.regs[ESP]));
                cpu.regs[ESP] = cpu.regs[ESP].wrapping_add(4).wrapping_add(extra);
                if back != to {
                    cpu.eip = back;
                    return Flow::Leave;
                }
            }
            Self::Jmp { target } => {
                cpu.eip = target;
                return Flow::Leave;
            }
            Self::Call { target, next } => {
                ok!(push(cpu, mem, next));
                cpu.eip = target;
                return Flow::Leave;
            }
            Self::CallMem { ea, next } => {
                let target = ok!(mem.read_u32(ea.addr(&cpu.regs)));
                ok!(push(cpu, mem, next));
                cpu.eip = target;
                return Flow::Leave;
            }
            Self::Ret { extra } => {
                cpu.eip = ok!(mem.read_u32(cpu.regs[ESP]));
                cpu.regs[ESP] = cpu.regs[ESP].wrapping_add(4).wrapping_add(extra);
                return Flow::Leave;
            }
            Self::Slow { insn } => {
                lazy.settle(&mut cpu.eflags);
                let insn = &insns[insn as usize];
                cpu.eip = at();
                ok!(cpu.execute(mem, insn));
                if branches(insn.op) {
                    return Flow::Leave;
                }
            }
        }
        Flow::Next
    }
}

#[inline(always)]
fn push(cpu: &mut Cpu, mem: &mut Memory, v: u32) -> Result<(), Exception> {
    let sp = cpu.regs[usize::from(reg::ESP)].wrapping_sub(4);
    mem.write_u32(sp, v)?;
    cpu.regs[usize::from(reg::ESP)] = sp;
    Ok(())
}

/// `op r32, b`.
#[inline(always)]
fn arith(cpu: &mut Cpu, lazy: &mut Lazy, op: Arith, d: u8, b: u32) {
    let d = usize::from(d & 7);
    let a = cpu.regs[d];
    let (kind, r) = match op {
        Arith::Add => (LazyKind::Add, a.wrapping_add(b)),
        Arith::Sub | Arith::Cmp => (LazyKind::Sub, a.wrapping_sub(b)),
        Arith::And | Arith::Test => (LazyKind::Logic, a & b),
        Arith::Or => (LazyKind::Logic, a | b),
        Arith::Xor => (LazyKind::Logic, a ^ b),
    };
    if op.stores() {
        cpu.regs[d] = r;
    }
    *lazy = Lazy { kind, a, b, r };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::PAGE_SIZE;
    use crate::x86::decode;

    const CODE: u32 = 0x0100_0000;
    const DATA: u32 = 0x0200_0000;

    /// A small deterministic random source.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 16) as u32
        }

        fn below(&mut self, n: u32) -> u32 {
            self.next() % n
        }

        fn byte(&mut self) -> u8 {
            self.next() as u8
        }

        fn pick<T: Copy>(&mut self, of: &[T]) -> T {
            of[self.below(of.len() as u32) as usize]
        }

        /// ModRM (with SIB and displacement): `reg` field and a register or memory operand.
        fn modrm(&mut self, reg: u8, code: &mut Vec<u8>) {
            let mode = self.pick(&[0u8, 1, 1, 2, 3, 3]);
            let rm = self.byte() & 7;
            code.push(mode << 6 | (reg & 7) << 3 | rm);
            if mode == 3 {
                return;
            }
            let mut disp32 = mode == 2 || (mode == 0 && rm == 5);
            if rm == 4 {
                let sib = self.byte();
                code.push(sib);
                disp32 |= mode == 0 && sib & 7 == 5;
            }
            if mode == 1 {
                code.push(self.byte());
            } else if disp32 {
                // Absolute addresses near the data, offsets small.
                let v = if mode == 0 { DATA + self.below(0x4000) } else { self.below(0x200).wrapping_sub(0x100) };
                code.extend(v.to_le_bytes());
            }
        }

        fn insn(&mut self, code: &mut Vec<u8>) {
            let r = self.byte() & 7;
            match self.below(24) {
                0..=2 => {
                    code.push(self.pick(&[0x89, 0x8B, 0x8B]));
                    self.modrm(r, code);
                }
                3 => {
                    code.extend([0x66, self.pick(&[0x89, 0x8B])]);
                    self.modrm(r, code);
                }
                4 => {
                    code.push(self.pick(&[0x88, 0x8A]));
                    self.modrm(r, code);
                }
                5..=8 => {
                    // `op r/m32, r32` and `op r32, r/m32` of all eight groups.
                    code.push((self.byte() & 7) << 3 | self.pick(&[1, 3]));
                    self.modrm(r, code);
                }
                9..=10 => {
                    let wide = self.below(2) == 0;
                    code.push(if wide { 0x81 } else { 0x83 });
                    self.modrm(r, code);
                    if wide {
                        code.extend(self.next().to_le_bytes());
                    } else {
                        code.push(self.byte());
                    }
                }
                11 => {
                    code.push(0x85);
                    self.modrm(r, code);
                }
                12 => {
                    code.push(0xF7);
                    self.modrm(0, code);
                    code.extend(self.next().to_le_bytes());
                }
                13 => {
                    code.push(0x8D);
                    let at = code.len();
                    self.modrm(r, code);
                    // `lea` has no register form.
                    if code[at] >> 6 == 3 {
                        code[at] = 0x43;
                        code.push(self.byte());
                    }
                }
                14 => code.push(0x50 | r),
                15 => code.push(0x58 | r),
                16 => {
                    code.push(0x68);
                    code.extend(self.next().to_le_bytes());
                }
                17 => {
                    code.push(0xB8 | r);
                    code.extend((DATA + self.below(0x8000)).to_le_bytes());
                }
                18 => {
                    code.push(0xC7);
                    self.modrm(0, code);
                    code.extend(self.next().to_le_bytes());
                }
                // Readers and partial writers of the flags.
                19 => code.push(self.pick(&[0x40, 0x48]) | r),
                20 => {
                    code.extend([0x0F, 0x90 | (self.byte() & 15), 0xC0 | r]);
                }
                21 => code.push(self.pick(&[0x9C, 0x9D, 0xF8, 0xF9, 0xF5, 0x9F, 0x9E])),
                22 => {
                    code.extend([0xC1, 0xC0 | self.pick(&[0u8, 1, 4, 5, 7]) << 3 | r, self.byte() & 31]);
                }
                // Calls and jumps forward, returns: with a call before it a return is often its own.
                23 => {
                    code.push(self.pick(&[0xE8, 0xE8, 0xE9]));
                    code.extend(self.below(24).to_le_bytes());
                }
                24 | 25 => code.push(0xC3),
                // A short jump forward, usually into the middle of what follows.
                _ => code.extend([0x70 | (self.byte() & 15), self.below(12) as u8]),
            }
        }
    }

    fn fetch(mem: &Memory, at: u32) -> Option<Insn> {
        let mut buf = [0; 15];
        mem.read_bytes(at, &mut buf).ok()?;
        decode(&buf, at).ok()
    }

    /// Runs up to `limit` instructions one at a time.
    fn single(cpu: &mut Cpu, mem: &mut Memory, limit: u64) -> (u64, Option<Exception>) {
        for n in 0..limit {
            let Some(insn) = fetch(mem, cpu.eip) else { return (n, None) };
            if let Err(e) = cpu.execute(mem, &insn) {
                return (n, Some(e));
            }
        }
        (limit, None)
    }

    /// Random programs leave the same registers, flags and memory (and fail at the same
    /// place) whether they run by blocks or one instruction at a time.
    #[test]
    fn blocks_equal_single_steps() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let (mut faults, mut total) = (0, 0u64);
        for round in 0..600 {
            let mut code = Vec::new();
            for _ in 0..40 {
                rng.insn(&mut code);
            }
            let mut mem = Memory::new();
            mem.map(CODE, PAGE_SIZE);
            mem.map(DATA, PAGE_SIZE);
            mem.write_bytes(CODE, &code).unwrap();
            // Behind the code only `hlt`s.
            mem.fill(CODE + code.len() as u32, 0x100, 0xF4).unwrap();
            for i in 0..0x1000 {
                let v = if rng.below(3) == 0 { rng.next() } else { DATA + rng.below(0x8000) };
                mem.write_u32(DATA + 4 * i, v).unwrap();
            }
            let mut cpu = Cpu::new();
            cpu.eip = CODE;
            for r in &mut cpu.regs {
                *r = if rng.below(4) == 0 { rng.below(16) } else { DATA + 0x200 + rng.below(0x3000) };
            }
            cpu.regs[4] = DATA + 0x8000;

            let (mut cpu1, mut mem1) = (cpu.clone(), mem.clone());
            let (mut cache, mut lazy) = (BlockCache::new(CODE, PAGE_SIZE), Lazy::NONE);
            for _ in 0..200 {
                let mut steps = 0;
                let Some(ran) = cache.run(&mut cpu, &mut mem, &mut lazy, &mut steps, fetch) else { break };
                let stopped = ran.err();
                // A block runs to its end, so the single steps follow its count.
                let (n, e) = single(&mut cpu1, &mut mem1, steps + u64::from(stopped.is_some()));
                assert_eq!((n, &e), (steps, &stopped), "round {round}");
                let mut settled = cpu.clone();
                lazy.clone().settle(&mut settled.eflags);
                assert_eq!(settled, cpu1, "round {round} ({e:?})");
                total += steps;
                match e {
                    None => {}
                    // Go on behind the faulting instruction with good addresses.
                    Some(Exception::Fault(_)) => {
                        faults += 1;
                        let len = fetch(&mem, cpu.eip).unwrap().len;
                        for c in [&mut cpu, &mut cpu1] {
                            c.eip += u32::from(len);
                            c.regs = [0x300, 0x10, 0x1200, 0x40, 0x8000, 0x2000, 0x3000, 4]
                                .map(|r| if r < 0x100 { r } else { DATA + r });
                        }
                    }
                    Some(_) => break,
                }
            }
            for page in [CODE, DATA] {
                let (mut a, mut b) = (vec![0; PAGE_SIZE as usize], vec![0; PAGE_SIZE as usize]);
                mem.read_bytes(page, &mut a).unwrap();
                mem1.read_bytes(page, &mut b).unwrap();
                assert!(a == b, "round {round}: memory at {page:#x}");
            }
        }
        // The programs must get somewhere, or the comparison says nothing.
        assert!(total > 10_000 && faults > 100, "{total} steps, {faults} faults");
    }

    /// Every condition code and the settled flags after every lazy operation, on the values
    /// around the limits, against [`Cpu::execute`].
    #[test]
    fn lazy_flags_equal_the_flags() {
        let values = [0, 1, 2, 0xF, 0x10, 0x7FFF_FFFE, 0x7FFF_FFFF, 0x8000_0000, 0x8000_0001, 0xFFFF_FFFE, u32::MAX];
        let ops = [
            (Arith::Add, 0x01u8),
            (Arith::Or, 0x09),
            (Arith::And, 0x21),
            (Arith::Sub, 0x29),
            (Arith::Xor, 0x31),
            (Arith::Cmp, 0x39),
            (Arith::Test, 0x85),
        ];
        for (op, code) in ops {
            for a in values {
                for b in values {
                    let mut mem = Memory::new();
                    let (mut plain, mut lazy) = (Cpu::new(), Lazy::NONE);
                    (plain.regs[0], plain.regs[1]) = (a, b);
                    let mut fast = plain.clone();
                    // `op eax, ecx`
                    plain.execute(&mut mem, &decode(&[code, 0xC8], 0).unwrap()).unwrap();
                    arith(&mut fast, &mut lazy, op, 0, b);
                    assert_eq!(fast.regs, plain.regs, "{op:?} {a:#x} {b:#x}");
                    for c in 0..16 {
                        let mut cpu = fast.clone();
                        let got = lazy.clone().cond(&mut cpu, Cond(c));
                        assert_eq!(
                            got,
                            plain.cond(Cond(c)),
                            "{op:?} {a:#x} {b:#x}, condition {}",
                            Cond::NAMES[usize::from(c)]
                        );
                    }
                    lazy.settle(&mut fast.eflags);
                    assert_eq!(fast.eflags, plain.eflags, "{op:?} {a:#x} {b:#x}");
                }
            }
        }
    }

    #[test]
    fn rep_stos_across_pages() {
        for (at, size) in [(DATA + PAGE_SIZE - 6, 0xABu8), (DATA + PAGE_SIZE - 8, 0xAB), (DATA + 1, 0xAA)] {
            let mut mem = Memory::new();
            mem.map(CODE, PAGE_SIZE);
            mem.map(DATA, 2 * PAGE_SIZE);
            mem.write_bytes(CODE, &[0xF3, size]).unwrap();
            let mut cpu = Cpu::new();
            (cpu.eip, cpu.regs[0], cpu.regs[1], cpu.regs[7]) = (CODE, 0x0403_0201, 5, at);
            let insn = fetch(&mem, CODE).unwrap();
            cpu.execute(&mut mem, &insn).unwrap();
            let unit: u32 = if size == 0xAB { 4 } else { 1 };
            assert_eq!((cpu.regs[1], cpu.regs[7]), (0, at + 5 * unit));
            for i in 0..5 * unit {
                let want = if unit == 4 { (i % 4) as u8 + 1 } else { 1 };
                assert_eq!(mem.read_u8(at + i), Ok(want), "byte {i}");
            }
            assert_eq!((mem.read_u8(at - 1), mem.read_u8(at + 5 * unit)), (Ok(0), Ok(0)));
        }
    }
}
