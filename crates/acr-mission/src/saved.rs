//! The scripts in a savegame, next to the world ([`acr_sim::saved`]): the state of the API
//! layer and of each DLL's machine. Texts, strings and the DLLs themselves come from the game
//! files again.

use std::borrow::Cow;
use std::collections::BTreeMap;

use acr_sim::Command;
use serde::{Deserialize, Serialize};

use crate::state::ScriptState;
use crate::vm::{SavedVm, ScriptVm};
use crate::{AiScript, Scripts};

/// The state of [`Scripts`] as a savegame stores it.
#[derive(Debug, Serialize, Deserialize)]
pub struct SavedScripts<'a> {
    state: Cow<'a, ScriptState>,
    /// The files the scripts wrote.
    files: BTreeMap<Cow<'a, str>, Cow<'a, serde_bytes::Bytes>>,
    mission: Option<SavedVm<'a>>,
    /// The AI DLLs in the order of their machine numbers, each with its nations.
    ais: Vec<(SavedVm<'a>, Cow<'a, [u8]>)>,
    dip: Option<SavedVm<'a>>,
    dip_tick: Option<u64>,
    held: Cow<'a, [Command]>,
    ai_requests_seen: usize,
    center_found: [bool; 8],
}

impl Scripts {
    /// The scripts' state for a savegame; `None` while a question is open.
    pub fn save(&self) -> Option<SavedScripts<'_>> {
        if self.waiting || !self.answers.is_empty() {
            return None;
        }
        let files = &self.state.files;
        let written = self.state.written.iter().filter_map(|p| Some((Cow::Borrowed(&**p), files.get(p)?)));
        Some(SavedScripts {
            state: Cow::Borrowed(&self.state),
            files: written.map(|(p, data)| (p, Cow::Borrowed(serde_bytes::Bytes::new(data)))).collect(),
            mission: self.mission.as_ref().map(ScriptVm::save),
            ais: self.ais.iter().map(|a| (a.vm.save(), Cow::Borrowed(&*a.nations))).collect(),
            dip: self.dip.as_ref().map(ScriptVm::save),
            dip_tick: self.dip_tick,
            held: Cow::Borrowed(&self.held),
            ai_requests_seen: self.ai_requests_seen,
            center_found: self.center_found,
        })
    }

    /// Puts the scripts of a savegame on `self`, the scripts of the same game just started;
    /// `dll` reads a DLL by its game path. After an error `self` is unchanged.
    pub fn restore<'d>(
        &mut self,
        saved: SavedScripts<'_>,
        dll: impl Fn(&str) -> Option<&'d [u8]>,
    ) -> Result<(), String> {
        let load = |vm: SavedVm<'_>| {
            let data = dll(&vm.path).ok_or_else(|| format!("{} not found", vm.path))?;
            ScriptVm::restore(data, vm)
        };
        if saved.mission.is_some() != self.mission.is_some() || saved.dip.is_some() != self.dip.is_some() {
            return Err("the scripts differ".into());
        }
        let mission = saved.mission.map(load).transpose()?;
        let dip = saved.dip.map(load).transpose()?;
        let ais = saved
            .ais
            .into_iter()
            .map(|(vm, nations)| Ok::<_, String>(AiScript { vm: load(vm)?, nations: nations.into_owned() }));
        let ais = ais.collect::<Result<Vec<_>, _>>()?;

        let mut state = saved.state.into_owned();
        let fresh = &mut self.state;
        state.texts = std::mem::take(&mut fresh.texts);
        state.strings = std::mem::take(&mut fresh.strings);
        state.topo = fresh.topo.take();
        state.files = std::mem::take(&mut fresh.files);
        for (path, data) in saved.files {
            state.written.insert(path.clone().into_owned());
            state.files.insert(path.into_owned(), data.into_owned().into_vec());
        }
        self.state = state;
        self.mission = mission;
        self.ais = ais;
        self.dip = dip;
        self.dip_tick = saved.dip_tick;
        self.held = saved.held.into_owned();
        self.ai_requests_seen = saved.ai_requests_seen;
        self.center_found = saved.center_found;
        // Shown when the saved game was played.
        self.events.clear();
        self.errors.clear();
        Ok(())
    }
}
