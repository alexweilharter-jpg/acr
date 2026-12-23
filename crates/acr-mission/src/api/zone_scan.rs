//! A shortcut through the AI DLLs' busiest loops.
//!
//! In its army routine (May.dll 0x10009bf0) every AI keeps, for each of its armies, one group per
//! "top zone" with the units standing there, nearly all of them empty. It walks these lists
//! again and again: every zone's group is cleaned and counted, and for each group with units
//! the nearest zone with enemies is searched among all zones. With four computer players and a
//! map of a thousand zones that is 20 000 calls of `CleanGroup` a tick and more than four
//! fifths of the time the AIs take. All 17 AI DLLs hold the same machine code for it.
//!
//! When such a loop asks for an empty group, [`skip`] looks ahead and moves its counter on to
//! the last of the empty groups that follow, having done what the loop would have done for
//! those in between. The DLL then goes on with exactly the values it would have had.

use acr_script::memory::Memory;
use acr_script::runtime::Result;

use super::{Api, Call};

/// One of the loops, by its stack slots (`[ebp - n]`) and structure offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scan {
    /// The zone counter and the number of zones.
    zone: u32,
    zones: u32,
    /// The object with the list of group handles and where the list's address is in it.
    owner: u32,
    list: u32,
    /// Where the loop keeps the address of the zone's handle.
    handle: u32,
    /// The slot that counts the zones marked 2 (attacked) in the nation's table of zones.
    marked: Option<u32>,
}

/// Where the nation's object is in the stack frame, and its table of zone marks (`u16`).
const NATION: u32 = 0x04;
const MARKS: u32 = 0x91a0;

/// The code of the loops from the counter's increment to the jump back (May.dll 0x10009e2d and
/// 0x10009efb); `..` is a relocated or relative address. The second value is the return address
/// of the `CleanGroup` call, the third lists the calls of `__chkesp`.
const LOOPS: [(&str, u32, &[u32], Scan); 2] = [
    (
        "8b55c483c2018955c48b45c43b45c80f8da90100008b4de88b51498b45c48d0cc2894dc08bf48b55c052ff15........\
         83c4043bf4e8........8945bc8b45fc8b88a09100008b55c4668b0451668945b88b4db881e1ffff000083e10385c97423\
         8b55d00355bc8955d08b45b825ffff000083e00285c074098b4dcc83c101894dcceb23837dbc00741d8b55e883c2348bf4\
         528b45c050ff15........83c4083bf4e8........837dbc000f8408010000",
        0x30,
        &[0x35, 0xa2],
        Scan { zone: 0x3c, zones: 0x38, owner: 0x18, list: 0x49, handle: 0x40, marked: Some(0x34) },
    ),
    (
        "8b4da883c101894da88b55a83b55c87d678b45fc8b88a89100008b55a88d04d18945a48bf48b4da451ff15........\
         83c4043bf4e8........85c07439",
        0x2f,
        &[0x34],
        Scan { zone: 0x58, zones: 0x38, owner: NATION, list: 0x91a8, handle: 0x5c, marked: None },
    ),
];

/// The jumps that close the loops: offset from the loop's start and code.
const JUMPS: [(u32, &[u8]); 2] = [(0x1b9, &[0xe9, 0x42, 0xfe, 0xff, 0xff]), (0x76, &[0xeb, 0x88])];

/// `__chkesp`: returns at once when the comparison before the call held.
const CHKESP: [u8; 3] = [0x75, 0x01, 0xc3];

/// The loop whose call returns to `ret`, if it is one of them.
fn detect(mem: &Memory, ret: u32) -> Option<Scan> {
    let same = |at: u32, code: &[Option<u8>]| {
        let mut b = vec![0; code.len()];
        mem.read_bytes(at, &mut b).is_ok() && b.iter().zip(code).all(|(b, c)| c.is_none_or(|c| c == *b))
    };
    let exact = |at: u32, code: &[u8]| same(at, &code.iter().map(|&b| Some(b)).collect::<Vec<_>>());
    LOOPS.iter().zip(JUMPS).find_map(|(&(code, call, checks, scan), (back, jump))| {
        let start = ret.wrapping_sub(call);
        let code: Vec<Option<u8>> =
            code.as_bytes().chunks(2).map(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()).collect();
        let checked = |&at: &u32| {
            let at = start.wrapping_add(at);
            mem.read_u32(at + 1).is_ok_and(|rel| exact(at.wrapping_add(5).wrapping_add(rel), &CHKESP))
        };
        (same(start, &code) && exact(start.wrapping_add(back), jump) && checks.iter().all(checked)).then_some(scan)
    })
}

/// `CleanGroup` was called on an empty group: if one of the loops did it, its counter goes on
/// to the last of the empty groups that follow without a gap.
pub(super) fn skip(api: &mut Api, c: &mut Call) -> Result<()> {
    let key = (api.vm, c.raw.return_address()?);
    let known = api.st.zone_scans.get(&key).copied();
    let Some(s) = known.unwrap_or_else(|| {
        let scan = detect(c.raw.mem, key.1);
        api.st.zone_scans.insert(key, scan);
        scan
    }) else {
        return Ok(());
    };
    let ebp = c.raw.cpu.regs[usize::from(acr_script::x86::decode::reg::EBP)];
    let slot = |n: u32| ebp.wrapping_sub(n);
    let mem = &*c.raw.mem;
    let first = mem.read_u32(slot(s.zone))?;
    let zones = mem.read_u32(slot(s.zones))?;
    let list = mem.read_u32(mem.read_u32(slot(s.owner))?.wrapping_add(s.list))?;
    let handle = |zone: u32| list.wrapping_add(zone.wrapping_mul(8));
    if c.u32(0)? != handle(first) || zones > i32::MAX as u32 {
        return Ok(());
    }
    let marks = match s.marked {
        Some(_) => mem.read_u32(mem.read_u32(slot(NATION))?.wrapping_add(MARKS))?,
        None => 0,
    };
    let (mut zone, mut marked) = (first, 0);
    while zone + 1 < zones && api.empty_group(mem, handle(zone + 1)) {
        if s.marked.is_some() {
            marked += u32::from(mem.read_u16(marks.wrapping_add(2 * zone))? >> 1 & 1);
        }
        zone += 1;
    }
    if zone != first {
        let mem = &mut *c.raw.mem;
        mem.write_u32(slot(s.zone), zone)?;
        mem.write_u32(slot(s.handle), handle(zone))?;
        if let Some(count) = s.marked {
            let n = mem.read_u32(slot(count))?;
            mem.write_u32(slot(count), n.wrapping_add(marked))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use acr_script::heap::Heap;
    use acr_script::runtime::HostCall;
    use acr_script::x86::decode::{MAX_INSN_LEN, reg};
    use acr_script::x86::{Cpu, decode};
    use acr_sim::World;
    use acr_sim::catalog::Catalog;
    use acr_sim::formation::Formations;
    use acr_sim::map::MapGrid;

    use super::super::call::magic;
    use super::super::{Caller, function};
    use super::*;
    use crate::state::{Group, Member, ScriptSetup, ScriptState};
    use crate::texts::MissionTexts;

    const CODE: u32 = 0x1_0000;
    const CHECK: u32 = 0x1_0400;
    const IMPORTS: u32 = 0x1_0500;
    /// Where the two imports "are": `CleanGroup` and `RemoveGroup`.
    const CLEAN: u32 = 0x1_0600;
    const REMOVE: u32 = 0x1_0610;
    const FRAME: u32 = 0x1_8000;
    const OBJECT: u32 = 0x2_0000;
    const LIST: u32 = 0x3_0000;
    const ZONE_MARKS: u32 = 0x3_4000;

    /// What the loop leaves behind: registers, its stack frame, the zones it emptied, and how
    /// often it called `CleanGroup`.
    type Outcome = (Cpu, Vec<u8>, Vec<u32>, u32);

    /// Runs loop `k` over groups of these sizes, with or without the shortcut.
    fn run(k: usize, sizes: &[usize], marks: &[u16], shortcut: bool) -> Outcome {
        let (code, call, checks, scan) = LOOPS[k];
        let mut code: Vec<u8> = code
            .as_bytes()
            .chunks(2)
            .map(|h| u8::from_str_radix(std::str::from_utf8(h).unwrap(), 16).unwrap_or(0))
            .collect();
        let body = code.len();
        // The rest of the round, for groups with units: nothing.
        code.resize(JUMPS[k].0 as usize, 0x90);
        code.extend(JUMPS[k].1);
        let exit = CODE + code.len() as u32;
        // The loop makes at most two calls through the import table.
        let mut imports = [IMPORTS, IMPORTS + 4].into_iter();
        for i in 0..body - 1 {
            if code[i..i + 2] == [0xff, 0x15] {
                code[i + 2..i + 6].copy_from_slice(&imports.next().unwrap().to_le_bytes());
            }
        }
        for &at in checks {
            let rel = CHECK.wrapping_sub(CODE + at + 5);
            code[at as usize + 1..at as usize + 5].copy_from_slice(&rel.to_le_bytes());
        }

        let mut mem = Memory::new();
        mem.map(CODE, 0x3_0000);
        mem.write_bytes(CODE, &code).unwrap();
        mem.write_bytes(CHECK, &CHKESP).unwrap();
        for (at, v) in [
            (IMPORTS, CLEAN),
            (IMPORTS + 4, REMOVE),
            (FRAME - scan.zones, sizes.len() as u32),
            (FRAME - scan.owner, OBJECT),
            (FRAME - NATION, OBJECT),
            (OBJECT + scan.list, LIST),
            (OBJECT + MARKS, ZONE_MARKS),
        ] {
            mem.write_u32(at, v).unwrap();
        }
        let mut st = ScriptState::new(ScriptSetup::default(), MissionTexts::default());
        st.groups.clear();
        for (i, (&n, &mark)) in sizes.iter().zip(marks).enumerate() {
            let i = i as u32;
            mem.write_u16(LIST + 8 * i, i as u16).unwrap();
            mem.write_u32(LIST + 8 * i + 4, magic::GROUP).unwrap();
            mem.write_u16(ZONE_MARKS + 2 * i, mark).unwrap();
            st.groups.push(Group { members: vec![Member { id: 0, serial: 0 }; n], ..Group::default() });
        }
        let ret = CODE + call;
        assert_eq!(detect(&mem, ret), Some(scan), "the pattern fits its own code");
        assert_eq!(detect(&mem, ret + 1), None);
        if !shortcut {
            st.zone_scans.insert((1, ret), None);
        }

        let f = Formations::new(&Default::default(), &Default::default());
        let mut world = World::new(Arc::new(MapGrid::open(1)), Arc::new(Catalog::new()), Arc::new(f));
        let (mut commands, mut events) = (Vec::new(), Vec::new());
        let mut heap = Heap::new(0x4_0000, 0x5_0000);
        let mut cpu = Cpu::new();
        cpu.regs[usize::from(reg::ESP)] = FRAME - 0x200;
        cpu.regs[usize::from(reg::EBP)] = FRAME;
        // Behind the counter's increment, as the loops are entered.
        cpu.eip = CODE + 9;
        let (mut cleaned, mut removed) = (0, Vec::new());
        while cpu.eip != exit {
            if cpu.eip == CLEAN || cpu.eip == REMOVE {
                let sp = cpu.regs[usize::from(reg::ESP)];
                let back = mem.read_u32(sp).unwrap();
                let mut raw = HostCall {
                    dll: "test",
                    name: "CleanGroup",
                    cpu: &mut cpu,
                    mem: &mut mem,
                    heap: &mut heap,
                    memo: &mut 0,
                };
                let result = if raw.cpu.eip == REMOVE {
                    removed.push((raw.arg(0).unwrap() - LIST) / 8);
                    0
                } else {
                    cleaned += 1;
                    let mut api = Api {
                        st: &mut st,
                        world: &mut world,
                        commands: &mut commands,
                        events: &mut events,
                        caller: Caller::Ai(1),
                        vm: 1,
                        dip: None,
                    };
                    let group = usize::from(raw.mem.read_u16(raw.arg(0).unwrap()).unwrap());
                    if api.st.groups[group].members.is_empty() {
                        (function("CleanGroup").unwrap().handler)(&mut api, &mut Call { raw: &mut raw }).unwrap()
                    } else {
                        // The test's units do not exist: `CleanGroup` would drop them.
                        api.st.groups[group].members.len() as u32
                    }
                };
                cpu.regs[usize::from(reg::EAX)] = result;
                cpu.regs[usize::from(reg::ESP)] = sp + 4;
                cpu.eip = back;
                continue;
            }
            let mut b = [0; MAX_INSN_LEN];
            mem.read_bytes(cpu.eip, &mut b).unwrap();
            cpu.execute(&mut mem, &decode(&b, cpu.eip).unwrap()).unwrap();
        }
        let mut frame = vec![0; 0x80];
        mem.read_bytes(FRAME - 0x80, &mut frame).unwrap();
        (cpu, frame, removed, cleaned)
    }

    /// The loops end with the same registers, variables and calls as without the shortcut.
    #[test]
    fn shortcut_changes_nothing_but_the_number_of_calls() {
        let mut random = 0x9E37_79B9u32;
        let mut next = |n: u32| {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (random >> 16) % n
        };
        for round in 0..24 {
            // From all empty to all taken; also a map without zones and one with a single one.
            let zones = [0, 1, 2, 40][round % 4];
            let sizes: Vec<usize> =
                (0..zones).map(|_| if next(24) < round as u32 { 1 + next(3) as usize } else { 0 }).collect();
            let marks: Vec<u16> = (0..zones).map(|_| next(5) as u16).collect();
            for k in 0..LOOPS.len() {
                let (cpu, frame, removed, calls) = run(k, &sizes, &marks, true);
                let (cpu1, frame1, removed1, calls1) = run(k, &sizes, &marks, false);
                assert_eq!((cpu, frame, removed), (cpu1, frame1, removed1), "loop {k}, {sizes:?}, {marks:?}");
                assert_eq!(calls1 as usize, zones, "one call per zone");
                let runs = sizes.chunk_by(|a, b| *a == 0 && *b == 0).count();
                assert_eq!(calls as usize, runs, "one call per run of empty zones: {sizes:?}");
            }
        }
    }
}
