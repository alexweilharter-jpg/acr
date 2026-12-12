//! ACR's conquest mode, stage 1: a small fixed campaign over eight provinces of north-eastern
//! North America around 1755. Not in the original game; nothing here follows `dmcr.exe`.
//!
//! The player leads Britain. Each turn the player picks one attack from a British province
//! on a neighbouring one; the attack is fought as a field battle ([`Battle`], played through
//! [`crate::acr_missions::AcrMission::Conquest`]). Afterwards every province gains a
//! regiment and the computer factions make their moves, which are resolved without a
//! battle. The campaign is won when Britain holds every province and lost when it holds none.
//! `docs/conquest.md` describes the rules.

use std::fmt::Write as _;

/// The factions: Britain is the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Faction {
    Britain,
    France,
    Iroquois,
    Hurons,
}

impl Faction {
    pub const ALL: [Faction; 4] = [Faction::Britain, Faction::France, Faction::Iroquois, Faction::Hurons];

    pub fn index(self) -> u8 {
        self as u8
    }

    pub fn from_index(i: u8) -> Option<Self> {
        Self::ALL.get(usize::from(i)).copied()
    }

    pub fn name(self) -> &'static str {
        match self {
            Faction::Britain => "Briten",
            Faction::France => "Franzosen",
            Faction::Iroquois => "Irokesen",
            Faction::Hurons => "Huronen",
        }
    }

    /// The nation in `TEXT\NATIONS.TXT` order (MAY SPAIN ENGLAND FRANCE USA INCAS ACTEC
    /// PUEBLO DELAVAR HURONI IROKEZ ...).
    pub fn nation(self) -> usize {
        match self {
            Faction::Britain => 2,
            Faction::France => 3,
            Faction::Iroquois => 10,
            Faction::Hurons => 9,
        }
    }

    /// The soldiers of one regiment (unit type ids of the nation's `.NDS`).
    pub fn regiment(self) -> [&'static str; REGIMENT] {
        match self {
            Faction::Britain => ["EngM18(EN)", "EngM18(EN)", "EngM18(EN)", "EngM18(EN)", "EngPik(EN)", "EngPik(EN)"],
            Faction::France => ["FrnM18(FR)", "FrnM18(FR)", "FrnM18(FR)", "FrnM18(FR)", "FrnPik(FR)", "FrnPik(FR)"],
            Faction::Iroquois => ["IroTam(IR)", "IroTam(IR)", "IroTam(IR)", "IroTam(IR)", "IroLut(IR)", "IroLut(IR)"],
            Faction::Hurons => ["HurLut(HU)", "HurLut(HU)", "HurLut(HU)", "HurLut(HU)", "HurS15(HU)", "HurS15(HU)"],
        }
    }

    /// France and the Hurons are allies and never attack each other.
    fn allied(self, other: Faction) -> bool {
        self == other
            || matches!((self, other), (Faction::France, Faction::Hurons) | (Faction::Hurons, Faction::France))
    }
}

/// Soldiers in one regiment.
pub const REGIMENT: usize = 6;
/// Most regiments in one province (and in one battle).
pub const MAX_REGIMENTS: u8 = 10;

pub struct Province {
    pub name: &'static str,
    pub neighbours: &'static [u8],
}

pub const PROVINCES: [Province; 8] = [
    Province { name: "Neuengland", neighbours: &[1, 2, 3] },
    Province { name: "New York", neighbours: &[0, 4, 5, 7] },
    Province { name: "Akadien", neighbours: &[0, 3] },
    Province { name: "Québec", neighbours: &[0, 2, 4] },
    Province { name: "Montréal", neighbours: &[1, 3, 5, 6] },
    Province { name: "Irokesenland", neighbours: &[1, 4, 6, 7] },
    Province { name: "Huronien", neighbours: &[4, 5, 7] },
    Province { name: "Ohio-Tal", neighbours: &[1, 5, 6] },
];

const N: usize = PROVINCES.len();

/// One field battle of the campaign: Britain attacks province `to` from `from`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battle {
    pub from: u8,
    pub to: u8,
    pub attackers: u8,
    pub defenders: u8,
    pub enemy: Faction,
}

impl Battle {
    /// The identifier kept in savegames.
    pub fn id(&self) -> String {
        format!("conquest:{}:{}:{}:{}:{}", self.from, self.to, self.attackers, self.defenders, self.enemy.index())
    }

    pub fn from_id(id: &str) -> Option<Self> {
        let mut it = id.strip_prefix("conquest:")?.split(':').map(|s| s.parse::<u8>().ok());
        let mut next = || it.next().flatten();
        let b = Battle {
            from: next()?,
            to: next()?,
            attackers: next()?,
            defenders: next()?,
            enemy: Faction::from_index(next()?)?,
        };
        (usize::from(b.from) < N && usize::from(b.to) < N).then_some(b)
    }

    pub fn title(&self) -> String {
        format!(
            "Eroberung: {} angreifen ({} gegen {})",
            PROVINCES[usize::from(self.to)].name,
            self.attackers,
            self.defenders
        )
    }
}

/// The state of a campaign.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Campaign {
    pub turn: u16,
    pub owner: [Faction; N],
    pub regiments: [u8; N],
    /// What happened in the last turn, one line each.
    pub log: Vec<String>,
}

impl Default for Campaign {
    fn default() -> Self {
        use Faction::*;
        Campaign {
            turn: 1,
            owner: [Britain, Britain, France, France, France, Iroquois, Hurons, France],
            regiments: [4, 3, 2, 4, 3, 3, 3, 2],
            log: vec!["Der Feldzug beginnt. Erobern Sie alle Provinzen für die britische Krone.".to_owned()],
        }
    }
}

impl Campaign {
    /// The text file kept with the player profile.
    pub fn write(&self) -> Vec<u8> {
        let mut s = format!("ACRCONQUEST 1\n{}\n", self.turn);
        for i in 0..N {
            let _ = writeln!(s, "{} {}", self.owner[i].index(), self.regiments[i]);
        }
        for line in &self.log {
            let _ = writeln!(s, "{}", line.replace('\n', " "));
        }
        s.into_bytes()
    }

    pub fn read(bytes: &[u8]) -> Option<Self> {
        let text = String::from_utf8_lossy(bytes);
        let mut lines = text.lines();
        if lines.next()? != "ACRCONQUEST 1" {
            return None;
        }
        let turn = lines.next()?.trim().parse().ok()?;
        let mut c = Campaign { turn, log: Vec::new(), ..Campaign::default() };
        for i in 0..N {
            let mut it = lines.next()?.split_whitespace().map(|v| v.parse::<u8>().ok());
            c.owner[i] = Faction::from_index(it.next()??)?;
            c.regiments[i] = it.next()??.clamp(1, MAX_REGIMENTS);
        }
        c.log = lines.map(str::to_owned).collect();
        Some(c)
    }

    /// The campaign stored as `bytes`, or a new one when there is none or it has ended
    /// (keeping the last turn's events).
    pub fn current(bytes: Option<&[u8]>) -> Self {
        match bytes.and_then(Self::read) {
            Some(c) if !c.won() && !c.lost() => c,
            Some(old) => {
                let mut c = Campaign { log: old.log, ..Campaign::default() };
                c.log.push("Ein neuer Feldzug beginnt.".to_owned());
                c
            }
            None => Campaign::default(),
        }
    }

    pub fn won(&self) -> bool {
        self.owner.iter().all(|&f| f == Faction::Britain)
    }

    pub fn lost(&self) -> bool {
        !self.owner.contains(&Faction::Britain)
    }

    /// The attacks the player can choose this turn.
    #[allow(clippy::needless_range_loop)]
    pub fn battles(&self) -> Vec<Battle> {
        let mut out = Vec::new();
        for from in 0..N {
            if self.owner[from] != Faction::Britain || self.regiments[from] < 2 {
                continue;
            }
            for &to in PROVINCES[from].neighbours {
                let enemy = self.owner[usize::from(to)];
                if enemy != Faction::Britain {
                    out.push(Battle {
                        from: from as u8,
                        to,
                        attackers: self.regiments[from] - 1,
                        defenders: self.regiments[usize::from(to)],
                        enemy,
                    });
                }
            }
        }
        out
    }

    /// Applies the player's battle and plays the rest of the turn. `survivors` are the
    /// regiments left of each side (attacker, defender), from the soldiers alive at the end.
    pub fn finish_battle(&mut self, b: &Battle, won: bool, survivors: (u8, u8)) {
        let (from, to) = (usize::from(b.from), usize::from(b.to));
        // Only apply a battle that still fits the campaign (an old savegame may not).
        if self.owner[from] != Faction::Britain || self.owner[to] != b.enemy {
            return;
        }
        self.log.clear();
        let name = PROVINCES[to].name;
        if won {
            self.owner[to] = Faction::Britain;
            self.regiments[to] = survivors.0.clamp(1, MAX_REGIMENTS);
            self.regiments[from] = 1;
            self.log.push(format!("Sieg! {name} ist jetzt britisch."));
        } else {
            self.regiments[from] = 1;
            self.regiments[to] = survivors.1.clamp(1, MAX_REGIMENTS);
            self.log.push(format!("Der Angriff auf {name} ist gescheitert."));
        }
        self.end_turn();
    }

    /// Every province gains a regiment; then the computer factions attack.
    #[allow(clippy::needless_range_loop)]
    fn end_turn(&mut self) {
        if self.won() {
            self.log.push("Alle Provinzen sind britisch. Der Feldzug ist gewonnen!".to_owned());
            return;
        }
        let mut moved = [false; N];
        for faction in [Faction::France, Faction::Iroquois, Faction::Hurons] {
            for from in 0..N {
                if self.owner[from] != faction || moved[from] || self.regiments[from] < 3 {
                    continue;
                }
                // The weakest hostile neighbour, if clearly weaker.
                let target = PROVINCES[from]
                    .neighbours
                    .iter()
                    .map(|&t| usize::from(t))
                    .filter(|&t| !faction.allied(self.owner[t]))
                    .min_by_key(|&t| (self.regiments[t], t));
                let Some(to) = target else { continue };
                let (a, d) = (self.regiments[from] - 1, self.regiments[to]);
                if a < d + 2 {
                    continue;
                }
                let (attacked, place) = (self.owner[to], PROVINCES[to].name);
                self.regiments[from] = 1;
                moved[from] = true;
                moved[to] = true;
                let (won, left) = resolve(a, d);
                if won {
                    self.owner[to] = faction;
                    self.regiments[to] = left;
                    self.log.push(format!("Die {} erobern {place} von den {}.", faction.name(), attacked.name()));
                } else {
                    self.regiments[to] = left;
                    self.log.push(format!("Die {} greifen {place} an, werden aber abgewehrt.", faction.name()));
                }
            }
        }
        for r in &mut self.regiments {
            *r = (*r + 1).min(MAX_REGIMENTS);
        }
        self.turn += 1;
        if self.lost() {
            self.log.push("Britannien hat alle Provinzen verloren. Der Feldzug ist verloren.".to_owned());
        }
    }

    /// The briefing text: the last turn's events and the map.
    pub fn overview(&self) -> String {
        let mut s = format!("Eroberungsfeldzug, Zug {}.\n\n", self.turn);
        for line in &self.log {
            let _ = writeln!(s, "{line}");
        }
        s.push_str("\nProvinzen:\n");
        for (i, p) in PROVINCES.iter().enumerate() {
            let _ = writeln!(s, "{}: {} ({} Regimenter)", p.name, self.owner[i].name(), self.regiments[i]);
        }
        s.push_str(
            "\nWählen Sie einen Angriff aus der Liste. Ein Regiment bleibt in der Ausgangsprovinz zurück. \
             Nach der Schlacht erhält jede Provinz ein Regiment, dann ziehen die Gegner.",
        );
        s
    }
}

/// An automatic battle: the attacker wins when stronger; the winner keeps the difference
/// (at least one regiment).
fn resolve(attackers: u8, defenders: u8) -> (bool, u8) {
    if attackers > defenders {
        (true, (attackers - defenders / 2).max(1))
    } else {
        (false, (defenders - attackers / 2).max(1))
    }
}

/// The regiments that `alive` soldiers make up (a started regiment counts).
pub fn regiments(alive: usize) -> u8 {
    alive.div_ceil(REGIMENT).min(usize::from(MAX_REGIMENTS)) as u8
}

/// The profile entry of `player`'s campaign.
pub fn store_name(player: &str) -> String {
    format!("{player}-Eroberung")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_are_symmetric() {
        for (i, p) in PROVINCES.iter().enumerate() {
            for &n in p.neighbours {
                assert!(PROVINCES[usize::from(n)].neighbours.contains(&(i as u8)), "{} - {}", p.name, n);
            }
        }
    }

    #[test]
    fn save_round_trip_and_battle_ids() {
        let c = Campaign::default();
        assert_eq!(Campaign::read(&c.write()), Some(c.clone()));
        for b in c.battles() {
            assert_eq!(Battle::from_id(&b.id()), Some(b));
        }
        assert_eq!(Battle::from_id("conquest:9:0:1:1:0"), None);
    }

    #[test]
    fn a_won_battle_takes_the_province_and_the_turn_goes_on() {
        let mut c = Campaign::default();
        let b = *c.battles().iter().find(|b| b.to == 2).unwrap();
        assert_eq!((b.from, b.attackers, b.defenders), (0, 3, 2));
        c.finish_battle(&b, true, (2, 0));
        assert_eq!(c.owner[2], Faction::Britain);
        assert_eq!(c.turn, 2);
        // Every province has at least two regiments again, so the player can always attack.
        assert!(c.regiments.iter().all(|&r| r >= 2));
        assert!(!c.battles().is_empty());
        // Applying the same battle again changes nothing.
        let before = c.clone();
        c.finish_battle(&b, true, (2, 0));
        assert_eq!(c, before);
    }

    #[test]
    fn the_campaign_can_be_won() {
        let mut c = Campaign::default();
        for _ in 0..100 {
            if c.won() {
                break;
            }
            let b = c.battles()[0];
            c.finish_battle(&b, true, (b.attackers, 0));
        }
        assert!(c.won());
        assert!(c.overview().contains("gewonnen"));
    }
}
