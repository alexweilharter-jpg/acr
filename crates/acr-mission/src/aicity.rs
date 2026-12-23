//! The engine half of a computer player (`City`, 0x92df18): before every `ProcessAI` the city
//! lists what it could produce now (`EnumProp`, Megapolis.cpp), the AI DLL picks projects
//! with `TryUnit`/`TryUpgrade`, and afterwards the city carries them out (0x432871): units are
//! queued in their producer, buildings are placed near the city centre and built by
//! peasants.
//!
//! Build lists and availability come from acr-sim's tech tree (`[FIXED_PRODUCE]`,
//! `[ENABLED]`, `[ACCESSCONTROL]`), upgrades are researched with acr-sim's `PerformUpgrade`.
//! Buildings are placed by acr-sim's `aiplace` (the original's approximate place per kind and
//! exact site test); with a buildings collector the DLL sends the builders.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use acr_sim::catalog::usage;
use acr_sim::world::EntityId;
use acr_sim::{TypeId, World};

use crate::state::ScriptState;

/// A project the city could start now (`ProposedProject`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Prop {
    pub kind: TypeId,
    /// An upgrade project (`PKind` 1) instead of a unit; `kind` is then unused.
    pub upgrade: Option<acr_sim::tech::UpgradeId>,
    /// Building that produces it (`ProducerIndex`); `None` for buildings (peasants build).
    pub producer: Option<EntityId>,
    /// Price as a percentage of the stock (`GetMonsterCostPercent`): the largest
    /// `cost·100 / stock` over the resources, at least 1, 101 when nothing is in stock.
    pub percent: i32,
}

/// The AI city of a nation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct City {
    pub props: Vec<Prop>,
    /// `PRPIndex[type]`.
    pub index: BTreeMap<TypeId, usize>,
    /// `UPGIndex[upgrade]`.
    pub upgrade_index: BTreeMap<u16, usize>,
    /// `BestProj`: proposals the DLL accepted this call.
    pub best: Vec<usize>,
    /// `BuildingsCollector`, `UnitsCollector`, `EnemyBuildingsCollector` (City+0xf46..):
    /// script groups that collect the nation's new buildings, the units its AI produces and
    /// new enemy buildings.
    pub buildings_collector: Option<usize>,
    pub units_collector: Option<usize>,
    pub enemy_collector: Option<usize>,
}

/// `PERCONV[p]` (0x671508): `p·32768/100`.
pub fn perconv(p: i32) -> i32 {
    p * 32768 / 100
}

/// `GetMonsterCostPercent` (Megapolis.cpp 2671).
fn cost_percent(stock: &[i32; 8], cost: &[i32; 8]) -> i32 {
    let mut maxp = 0;
    for (s, c) in stock.iter().zip(cost) {
        if *s != 0 {
            let p = (c * 100 / s).max(1);
            maxp = maxp.max(p);
        }
    }
    if maxp == 0 { 101 } else { maxp }
}

/// Whether the scripts switched a type off for a nation (`EnableUnit(false)`).
fn disabled(world: &World, nation: u8, kind: TypeId) -> bool {
    let p = world.players.get(usize::from(nation));
    p.and_then(|p| p.manual_disable.get(usize::from(kind.0))).copied().unwrap_or(false)
}

/// `City::EnumProp`: every type an idle finished building (or any peasant) of the nation can
/// produce and the nation can afford.
pub fn enum_prop(st: &mut ScriptState, world: &World, nation: u8) {
    // A new list of proposals; the collector groups the DLL set (`SetUnitsCollector` etc.,
    // City+0xf46..) stay. ACR used to reset them too, so after the first call the AI's new
    // units and buildings never joined its groups: new peasants stood idle, no builders went
    // to new sites and the mines stayed empty (no stone or gold), so the city stalled.
    let old = &st.cities[usize::from(nation)];
    let mut city = City {
        units_collector: old.units_collector,
        buildings_collector: old.buildings_collector,
        enemy_collector: old.enemy_collector,
        ..City::default()
    };
    let stock = world.players[usize::from(nation)].resources;
    // Producer types with an idle producer, in type order (MinType..MaxType).
    let mut producers: BTreeMap<TypeId, Option<EntityId>> = BTreeMap::new();
    for u in world.units.iter().filter(|u| u.active() && u.owner == nation) {
        let t = world.catalog.get(u.kind);
        if u.building {
            if u.stage >= world.max_stage(u) && u.queue.is_empty() {
                producers.entry(u.kind).or_insert(Some(u.id));
            }
        } else if t.peasant {
            producers.entry(u.kind).or_insert(None);
        }
    }
    let tech = &world.catalog.tech;
    let player = &world.players[usize::from(nation)];
    for (ptype, producer) in producers {
        // The tech tree's build list (`[FIXED_PRODUCE]`), limited to what the nation may
        // produce now (`Enabled`, stage-dependent types: `economy::producible`).
        let list: Vec<TypeId> = match producer {
            Some(b) => acr_sim::economy::producible(world, b.0 as usize),
            None => tech
                .of(ptype)
                .map(|t| {
                    t.produce
                        .iter()
                        .copied()
                        .filter(|k| player.enabled.get(usize::from(k.0)).copied().unwrap_or(false))
                        .collect()
                })
                .unwrap_or_default(),
        };
        for s in list {
            if disabled(world, nation, s) || city.index.contains_key(&s) || city.props.len() >= 100 {
                continue;
            }
            let cost = acr_sim::economy::unit_cost(world, nation, s, None);
            if stock.iter().zip(&cost).any(|(s, c)| c > s) {
                continue;
            }
            let building = world.catalog.get(s).building;
            city.index.insert(s, city.props.len());
            city.props.push(Prop {
                kind: s,
                upgrade: None,
                producer: if building { None } else { producer },
                percent: cost_percent(&stock, &cost),
            });
        }
    }
    // Upgrades the idle buildings offer (`AddUpgr`), with the same price percentage.
    let idle: Vec<usize> = world
        .units
        .iter()
        .filter(|u| {
            u.active() && u.owner == nation && u.building && u.queue.is_empty() && u.stage >= world.max_stage(u)
        })
        .map(|u| u.id.0 as usize)
        .collect();
    for b in idle {
        for up in acr_sim::upgrade::available(world, b) {
            if city.upgrade_index.contains_key(&up.0)
                || city.props.len() >= 100
                || !acr_sim::upgrade::can_research(world, b, up)
            {
                continue;
            }
            let cost = world.catalog.tech.upgrade(up).cost;
            city.upgrade_index.insert(up.0, city.props.len());
            city.props.push(Prop {
                kind: TypeId(0),
                upgrade: Some(up),
                producer: Some(world.units[b].id),
                percent: cost_percent(&stock, &cost),
            });
        }
    }
    st.cities[usize::from(nation)] = city;
}

/// Carries out the projects the DLL accepted (0x432871), then the pending building project's
/// step.
pub fn execute(st: &mut ScriptState, world: &mut World, nation: u8) {
    let city = std::mem::take(&mut st.cities[usize::from(nation)]);
    for &k in &city.best {
        let Some(p) = city.props.get(k) else { continue };
        if let (Some(up), Some(b)) = (p.upgrade, p.producer) {
            // `PerformUpgrade` in the producer.
            acr_sim::upgrade::start(world, b.0 as usize, up);
        } else if let Some(ports) = ship_ports(world, nation, p.kind) {
            for b in ports {
                acr_sim::economy::produce(world, b, p.kind, false);
            }
        } else if let Some(b) = p.producer {
            // `ProduceByAI`: queued in the producer, paying the price; with a units collector
            // the unit joins it when it is born.
            if acr_sim::economy::produce(world, b.0 as usize, p.kind, false)
                && let Some(g) = city.units_collector
            {
                st.production.push(crate::state::Production { building: b, kind: p.kind, group: g, ready: 0 });
            }
        } else if world.catalog.get(p.kind).building {
            acr_sim::aiplace::accept(world, nation, p.kind);
        }
    }
    acr_sim::aiplace::process(world, nation, city.buildings_collector.is_some());
    feed_convertors(world, nation);
    st.cities[usize::from(nation)] = city;
}

/// Where a computer player builds a ship (`ProduceByAI` in Fight Back, 0x420b0a): one warship in
/// every port without work, except the one kept for the fishing boats (0x42099f, 0x420a54,
/// `acr_sim::desant`). They belong to no collector of the DLL. `None` for everything else,
/// ferries included: those are ordered from the producer the project found.
fn ship_ports(world: &World, nation: u8, kind: acr_sim::TypeId) -> Option<Vec<usize>> {
    let t = world.catalog.get(kind);
    let fishing = t.role.usage == usage::FISHER;
    if t.transport || !fishing && !acr_sim::fleet::is_warship(t) {
        return None;
    }
    let fishing_port = world.desant.cities[usize::from(nation & 7)].fishing_port;
    let idle = |u: &&acr_sim::Unit| u.queue.is_empty() && u.research.is_none();
    Some(
        acr_sim::desant::ports(world, nation)
            .filter(idle)
            .filter(|u| (Some(u.id) == fishing_port) == fishing)
            .map(|u| u.id.0 as usize)
            .collect(),
    )
}

/// Fight Back's barracks (`PEASANTCONVERTOR`) turn a peasant inside into the soldier at the
/// head of their queue. ACR: the computer player sends its nearest free peasant into each
/// such building whose queue waits for one (the AI DLLs never do; without this the AI's
/// barracks stand with full queues and it never trains an army).
fn feed_convertors(world: &mut World, nation: u8) {
    let catalog = world.catalog.clone();
    let waiting: Vec<usize> = world
        .units
        .iter()
        .enumerate()
        .filter(|(_, b)| {
            let bt = catalog.get(b.kind);
            b.living()
                && b.owner == nation
                && b.building
                && bt.economy.peasant_convertor
                && b.stage >= world.max_stage(b)
                && b.queue.first().is_some_and(|q| !catalog.get(q.kind).peasant)
        })
        .map(|(i, _)| i)
        .collect();
    for b in waiting {
        let id = world.units[b].id;
        let heading = world
            .units
            .iter()
            .filter(|u| {
                u.living()
                    && u.owner == nation
                    && matches!(u.orders.last(), Some(acr_sim::world::Order::Enter { building, .. }) if *building == id)
            })
            .count();
        let bu = &world.units[b];
        let wanted = bu.queue.iter().filter(|q| !catalog.get(q.kind).peasant).count();
        let inside = bu.inside.iter().filter(|id| catalog.get(world.units[id.0 as usize].kind).peasant).count();
        for _ in (inside + heading)..wanted {
            if !send_peasant(world, nation, b) {
                break;
            }
        }
    }
}

/// Sends the nation's nearest free peasant into building `b`; false if there is none.
fn send_peasant(world: &mut World, nation: u8, b: usize) -> bool {
    let catalog = world.catalog.clone();
    let pos = world.units[b].pos;
    let free = |u: &acr_sim::world::Unit| {
        u.active()
            && u.owner == nation
            && u.inside_of.is_none()
            && catalog.get(u.kind).peasant
            && !matches!(
                u.orders.last(),
                Some(acr_sim::world::Order::Build { .. } | acr_sim::world::Order::Enter { .. })
            )
    };
    let best = world
        .units
        .iter()
        .enumerate()
        .filter(|(_, u)| free(u))
        .min_by_key(|(_, u)| acr_sim::trig::norma(u.pos.x - pos.x, u.pos.y - pos.y))
        .map(|(i, _)| i);
    match best {
        Some(i) => acr_sim::economy::enter(world, i, b, 0x90, false),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use acr_formats::defs::UnitDef;
    use acr_sim::Pos;
    use acr_sim::catalog::{Catalog, ObjectType};
    use acr_sim::formation::Formations;
    use acr_sim::map::MapGrid;

    use super::*;

    /// Warships come from every idle port but the one kept for the fishing boats; ferries are
    /// left to the producer the project found.
    #[test]
    fn ports_share_warships_and_fishing_boats() {
        let mut c = Catalog::new();
        let mut add = |name: &str, extra: &str| {
            let def = format!("NAME {name}\r\nUSERLC 0 G SHADOW 0 0\r\n#STAND 9 1 0 0\r\nLIFE 500\r\n{extra}[END]\r\n");
            c.add(ObjectType::from_def(&format!("{name}(EN)"), &UnitDef::parse(def.as_bytes())))
        };
        let port =
            add("Por", "BUILDING\r\nLOCATION 0 0 64 64\r\nBUILDSTAGES 10\r\nPORT #POINT 14 40\r\nUSAGE PORT\r\n");
        let frigate = add("Fre", "MEDIA WATER\r\nUSAGE FREGAT\r\n");
        let fisher = add("Fis", "MEDIA WATER\r\nUSAGE FISHER\r\n");
        let ferry = add("Par", "MEDIA WATER\r\nTRANSPORT\r\nUSAGE PAROM\r\n");
        let peasant = add("Kri", "PEASANT\r\n");
        let mut w = World::new(Arc::new(MapGrid::open(1)), Arc::new(c), Arc::new(Formations::default()));
        let ports: Vec<EntityId> =
            (0..3).map(|k| w.spawn(port, 1, Pos::from_pixels(2000 + 800 * k, 2000), 0)).collect();
        w.spawn(port, 0, Pos::from_pixels(2000, 4000), 0);
        let index = |ids: &[EntityId]| Some(ids.iter().map(|id| id.0 as usize).collect::<Vec<_>>());
        w.desant.cities[1].fishing_port = Some(ports[1]);
        assert_eq!(ship_ports(&w, 1, frigate), index(&[ports[0], ports[2]]));
        assert_eq!(ship_ports(&w, 1, fisher), index(&[ports[1]]));
        assert_eq!(ship_ports(&w, 1, ferry), None);
        assert_eq!(ship_ports(&w, 1, peasant), None);
        w.desant.cities[1].fishing_port = None;
        assert_eq!(ship_ports(&w, 1, frigate), index(&ports), "no port to keep free");
        assert_eq!(ship_ports(&w, 1, fisher), index(&[]));
    }
}
