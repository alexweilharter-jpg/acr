//! The game API the scripts import from `dmcr.exe` (and `DipServer.dll`), implemented on the
//! ACR simulation.
//!
//! Every function is an [`ApiFn`]: its exported name, how complete the implementation is
//! ([`Status`]) and a handler. Handlers read their arguments through [`Call`], query and
//! change the [`World`] and the engine-side script state ([`ScriptState`]) and return `eax`.
//! Orders to units become [`acr_sim::Command`]s for the current tick; things the player
//! should see become [`MissionEvent`]s.
//!
//! The semantics come from the original functions in `dmcr.exe` 1.46; each handler names the
//! address it reproduces. `docs/script-runtime.md` has the coverage table.

mod aihelp;
mod aiobj;
pub mod call;
mod core;
mod dip;
mod economy;
mod fight_back;
pub mod game;
pub mod groups;
mod stubs;
mod tactics;
mod units;
mod util;
pub(crate) mod zone_scan;

pub use economy::run_production;

pub use util::{Circle, norma};

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use acr_script::runtime::{Host, HostCall, Result};
use acr_sim::{Command, World};

pub use call::{Call, Handle};

use crate::events::MissionEvent;
use crate::state::ScriptState;

/// How complete a function's implementation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Behaves like the original as far as the simulation models the game.
    Done,
    /// Implemented, with the named gap (usually a simulation feature that does not exist yet).
    Partial(&'static str),
    /// Returns a neutral value (documented per function) and changes nothing.
    Stub(&'static str),
}

pub type Handler = fn(&mut Api<'_>, &mut Call<'_, '_>) -> Result<u32>;

/// One API function.
pub struct ApiFn {
    /// Imported name (C++ names mangled, as in the import table).
    pub name: &'static str,
    /// Address of the original in `dmcr.exe` 1.46 (0 for `DipServer.dll` functions).
    pub original: u32,
    pub status: Status,
    pub handler: Handler,
}

/// All implemented functions in name order, and their positions by name (hashed: the AI DLLs
/// make tens of thousands of calls a tick, and an ordered lookup compared long mangled names).
struct Table {
    fns: Vec<&'static ApiFn>,
    by_name: HashMap<&'static str, usize, std::hash::BuildHasherDefault<NameHasher>>,
}

/// FxHash (rustc's) for the function names: they are the DLLs' import names, so the
/// standard hasher's protection against chosen keys only costs time on every call.
#[derive(Default)]
struct NameHasher(u64);

impl std::hash::Hasher for NameHasher {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(word)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let sorted: BTreeMap<&'static str, &'static ApiFn> =
            modules().flat_map(|m| m.iter()).map(|f| (f.name, f)).collect();
        let fns: Vec<&'static ApiFn> = sorted.into_values().collect();
        let by_name = fns.iter().enumerate().map(|(i, f)| (f.name, i)).collect();
        Table { fns, by_name }
    })
}

fn modules() -> impl Iterator<Item = &'static [ApiFn]> {
    // Later tables override earlier ones: real implementations replace the stubs.
    [
        stubs::FUNCTIONS,
        core::FUNCTIONS,
        game::FUNCTIONS,
        groups::FUNCTIONS,
        units::FUNCTIONS,
        economy::FUNCTIONS,
        tactics::FUNCTIONS,
        aiobj::FUNCTIONS,
        dip::FUNCTIONS,
        aihelp::FUNCTIONS,
        fight_back::FUNCTIONS,
    ]
    .into_iter()
}

/// Looks a function up by its imported name.
pub fn function(name: &str) -> Option<&'static ApiFn> {
    function_index(name).map(|i| table().fns[i])
}

/// The position of a function in [`functions`].
fn function_index(name: &str) -> Option<usize> {
    table().by_name.get(name).copied()
}

/// All functions in name order.
pub fn functions() -> impl Iterator<Item = &'static ApiFn> {
    table().fns.iter().copied()
}

/// Who is calling: the mission script or the AI of a nation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    Mission,
    /// An AI DLL working for this nation (`GetAINation`).
    Ai(u8),
    /// `DipServer.dll`.
    Diplomacy,
}

/// Everything a handler may touch during one script call.
pub struct Api<'a> {
    pub st: &'a mut ScriptState,
    pub world: &'a mut World,
    /// Orders for the current tick.
    pub commands: &'a mut Vec<Command>,
    pub events: &'a mut Vec<MissionEvent>,
    pub caller: Caller,
    /// Which machine is calling (0 = mission, 1.. = AI DLLs), for guest-memory caches.
    pub vm: u8,
    /// `DipServer.dll`'s machine, for the AI's calls into it (none while it runs itself).
    pub dip: Option<&'a mut crate::vm::ScriptVm>,
}

impl Host for Api<'_> {
    fn call(&mut self, raw: &mut HostCall<'_>) -> Result<u32> {
        // The name is looked up at the first call of an import; `memo` holds the index + 1.
        if *raw.memo == 0
            && let Some(i) = function_index(raw.name)
        {
            *raw.memo = i as u32 + 1;
        }
        let mut call = Call { raw };
        let Some(i) = (*call.raw.memo as usize).checked_sub(1) else {
            *self.st.unknown_calls.entry(call.name().to_owned()).or_default() += 1;
            return Ok(0);
        };
        let f = table().fns[i];
        self.st.calls.count(i);
        if !self.st.trace {
            return (f.handler)(self, &mut call);
        }
        let n = acr_script::dmcr::arg_count(f.name).unwrap_or(0);
        let args: Vec<String> =
            (0..u32::from(n)).map(|i| call.i32(i).map(|a| a.to_string()).unwrap_or_default()).collect();
        let r = (f.handler)(self, &mut call);
        let shown = match &r {
            Ok(v) => (*v as i32).to_string(),
            Err(e) => e.to_string(),
        };
        let line = format!("vm{} {}({}) -> {shown}", self.vm, f.name, args.join(", "));
        self.st.trace_log.push(line);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every function the original DLLs import has an entry.
    #[test]
    fn covers_every_import() {
        let missing: Vec<&str> =
            acr_script::dmcr::ARG_COUNTS.iter().map(|(n, _)| *n).filter(|n| function(n).is_none()).collect();
        assert!(missing.is_empty(), "{} functions missing: {missing:?}", missing.len());
        assert_eq!(
            functions().count(),
            272,
            "210 dmcr.exe functions, 8 more in Fight Back, 6 DipServer.dll functions, 48 dmcr.exe functions for DipServer"
        );
    }
}
