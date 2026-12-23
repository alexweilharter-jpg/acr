//! `mission-run`, `mission-api`: run original mission scripts headless on the simulation.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use acr_formats::{M3dMap, Vfs};
use acr_mission::{MissionEvent, ScriptSetup, Scripts};
use acr_sim::World;

use crate::{Command, Result};

pub const COMMANDS: &[Command] = &[
    Command {
        name: "mission-run",
        usage: "<game-dir> <mission-id|map.m3d|script.dll> [--ticks N] [--trace] [--ai] [--dip] [--dip-click TICK] [--units] [--land N] [--difficulty 0..4] [--teams 1,1,2]   \
                (run a mission with its script headless, print the event log)",
        run: |a| match a {
            [dir, mission, rest @ ..] => mission_run(Path::new(dir), mission, rest),
            _ => Err(crate::WRONG_ARGS.into()),
        },
    },
    Command {
        name: "mission-api",
        usage: "   (markdown coverage table of the script API implementation)",
        run: |a| match a {
            [] => mission_api(),
            _ => Err(crate::WRONG_ARGS.into()),
        },
    },
];

/// A mission to run: map, script and text file.
struct MissionFiles {
    map: String,
    /// `None` for maps without a script (random maps: only AIs and DipServer run).
    script: Option<String>,
    texts: Option<String>,
}

/// Resolves a mission id (`#columb1@`), a map path or a script path through `Missions.txt`.
fn resolve(vfs: &mut Vfs, what: &str) -> Result<MissionFiles> {
    let list = vfs.read("Missions\\Missions.txt").unwrap_or_default();
    let missions = acr_formats::missions::parse_missions(&list);
    let norm = acr_formats::normalize_path(what);
    let found = missions.iter().find(|m| {
        m.id.eq_ignore_ascii_case(what)
            || acr_formats::normalize_path(&m.map) == norm
            || acr_formats::normalize_path(&m.script) == norm
    });
    if let Some(m) = found {
        return Ok(MissionFiles {
            map: m.map.clone(),
            script: Some(m.script.clone()),
            texts: Some(m.description.clone()),
        });
    }
    if norm.starts_with("RN") && !vfs.contains(what) {
        return Ok(MissionFiles { map: what.to_owned(), script: None, texts: None });
    }
    if norm.ends_with(".M3D") {
        let m3d = M3dMap::parse(&vfs.read(what)?)?;
        let script = m3d.mission_dll.filter(|s| !s.is_empty());
        let texts = script.as_deref().map(|s| acr_mission::map_script_texts(s).0);
        return Ok(MissionFiles { map: what.to_owned(), script, texts });
    }
    Err(format!("{what}: not a mission id, map or script listed in Missions\\Missions.txt").into())
}

fn mission_run(dir: &Path, what: &str, rest: &[&str]) -> Result<()> {
    let mut ticks: u64 = 3000;
    let mut trace = false;
    let mut ai = false;
    let mut units = false;
    let mut dip = false;
    let mut dip_click: Option<u64> = None;
    let mut land: Option<u8> = None;
    let mut difficulty: Option<u8> = None;
    let mut teams = [0u8; 8];
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match *a {
            "--ticks" => ticks = it.next().ok_or("--ticks needs a number")?.parse()?,
            "--trace" => trace = true,
            "--ai" => ai = true,
            "--units" => units = true,
            "--dip" => dip = true,
            "--difficulty" => difficulty = Some(it.next().ok_or("--difficulty needs 0..=4")?.parse()?),
            "--land" => land = Some(it.next().ok_or("--land needs a number")?.parse()?),
            "--teams" => {
                let list = it.next().ok_or("--teams needs the nations' teams, such as 1,1,2 (0: none)")?;
                for (team, t) in teams.iter_mut().zip(list.split(',')) {
                    *team = t.parse()?;
                }
            }
            "--dip-click" => {
                dip = true;
                dip_click = Some(it.next().ok_or("--dip-click needs a tick")?.parse()?);
            }
            _ => return Err(crate::WRONG_ARGS.into()),
        }
    }
    let mut vfs = Vfs::open_game_dir(dir)?;
    let files = resolve(&mut vfs, what)?;
    println!(
        "map {}  script {}  texts {}",
        files.map,
        files.script.as_deref().unwrap_or("-"),
        files.texts.as_deref().unwrap_or("-")
    );
    let data = crate::sim::load_sim_data(&mut vfs);
    // A random map name (`RN1 <seed> <menu> <nations> <options>`) is generated, not read.
    let m3d = match acr_mapgen::Settings::from_name(&files.map).filter(|_| files.map.starts_with("RN")) {
        Some(s) if !vfs.contains(&files.map) => {
            // The AIs learn the landscape's land type like in the game.
            let res = vfs.read("Terrain\\Res.dat").ok().and_then(|b| acr_mapgen::ResDat::parse(&b));
            land = land.or(res.map(|r| r.land_type(usize::from(s.landscape))));
            acr_mapgen::generate(&s, &mut |p: &str| vfs.read(p).ok()).map_err(|e| format!("{e:?}"))?.map
        }
        _ => M3dMap::parse(&vfs.read(&files.map)?)?,
    };
    let (mut world, report) = World::from_map(&m3d, &data.shapes, Arc::new(data.catalog), Arc::new(data.formations));
    let mut m3d = m3d;
    if m3d.land_areas.is_none() && files.map.starts_with("RN") {
        // Generated random maps get their areas like in the game (map and scripts).
        let (land, water) = world.add_missing_areas();
        (m3d.land_areas, m3d.water_areas) = (land, m3d.water_areas.take().or(water));
    }
    if !report.unknown_types.is_empty() {
        println!("  {} unknown unit types", report.unknown_types.len());
    }
    let texts = files.texts.as_deref().and_then(|t| vfs.read(t).ok()).unwrap_or_default();
    let mut setup = ScriptSetup::default();
    if let Some(d) = difficulty {
        setup.difficulty[..7].fill(d);
    }
    let mut scripts = Scripts::new(&m3d, &world, &texts, setup);
    let mut strings = load_strings(&mut vfs);
    if let Some(s) = &files.script
        && let Ok(b) = vfs.read(&acr_mission::map_script_texts(s).1)
    {
        strings.add(&b);
    }
    scripts.set_strings(strings);
    scripts.trace = trace;
    if teams != [0; 8] {
        let masks = acr_sim::victory::team_alliances(&teams);
        world.set_alliances(masks);
        scripts.set_alliances(masks);
    }
    let t0 = Instant::now();
    if let Some(script) = &files.script {
        let dll = vfs.read(script)?;
        if let Err(e) = scripts.load_mission(&mut world, &dll, script) {
            println!("load failed: {e}");
        }
    }
    if dip {
        // DipServer reads its tribe descriptions and dialog pages through the archives.
        let paths: Vec<String> = vfs.list().map(|(p, _)| p.to_owned()).collect();
        for p in paths {
            let n = acr_formats::normalize_path(&p);
            if (n.starts_with("DIP/") || n.starts_with("MISSIONS/CASH/") || n.starts_with("MISSIONS/RES/"))
                && let Ok(b) = vfs.read(&p)
            {
                scripts.add_file(&p, b);
            }
        }
        match vfs
            .read("DipServer.dll")
            .map_err(|e| e.to_string())
            .and_then(|b| scripts.load_diplomacy(&mut world, &b, "DipServer.dll"))
        {
            Ok(()) => println!("DipServer.dll loaded"),
            Err(e) => println!("DipServer.dll: {e}"),
        }
    }
    let mut wanted: Vec<(u8, String)> = Vec::new();
    if ai {
        let nations = vfs.read("NATIONS.LST").unwrap_or_default();
        for n in 1..7u8 {
            if let Some(path) = scripts.ai_dll_for(&world, n, &nations) {
                wanted.push((n, path));
            } else if files.map.starts_with("RN") {
                // Without peasants (the sea map) only its fleet plays, as in the game.
                world.ai[usize::from(n)] = true;
            }
        }
    }
    if let Some(land) = land {
        // `StartAI`'s land type for the computer nations (2 and 4: the AIs use the water).
        for &(n, _) in &wanted {
            scripts.set_land_type(n, land);
        }
    }
    load_ais(&mut vfs, &mut scripts, &mut world, wanted);
    print_events(0, &mut scripts);
    print_counts("start", &world);
    if units {
        print_types(&world);
    }
    let mut ended = false;
    // The slowest ticks (scripts, AI and simulation), for hitches the average hides.
    let mut slowest: Vec<(std::time::Duration, u64, String)> = Vec::new();
    acr_sim::prof::enable(true);
    let mut over_frame = 0u32;
    let mut thousand = std::time::Duration::ZERO;
    let mut standstill = Standstill::default();
    for _ in 0..ticks {
        let tick_start = Instant::now();
        let requests = scripts.ai_requests();
        load_ais(&mut vfs, &mut scripts, &mut world, requests);
        let commands = scripts.tick(&mut world);
        if scripts.waiting() {
            // Headless: answer every question with OK (1) and rerun the tick.
            print_events(world.tick.0, &mut scripts);
            scripts.answer(1);
            continue;
        }
        world.step(&commands);
        let tick = world.tick.0;
        let took = tick_start.elapsed();
        over_frame += u32::from(took.as_millis() >= 16);
        thousand += took;
        // Where the time went: the scopes of `acr_sim::prof` from 2 ms on.
        let mut scopes = Vec::new();
        acr_sim::prof::drain_frame(|name, nanos, _| scopes.push((nanos, name)));
        if slowest.len() < 5 || slowest[4].0 < took {
            scopes.sort_by_key(|s| std::cmp::Reverse(s.0));
            let parts = scopes.iter().filter(|s| s.0 >= 2_000_000);
            let parts: Vec<_> = parts.map(|(n, name)| format!("{name} {:.1}", *n as f64 / 1e6)).collect();
            slowest.push((took, tick, parts.join(", ")));
            slowest.sort_by_key(|a| std::cmp::Reverse(a.0));
            slowest.truncate(5);
        }
        let events = print_events(tick, &mut scripts);
        if dip_click.is_some() && events.iter().any(|e| matches!(e, MissionEvent::Diplomacy { .. })) {
            dip_follow(&mut scripts, &mut world);
        }
        for e in events {
            if matches!(e, MissionEvent::Victory | MissionEvent::Defeat) {
                ended = true;
            }
        }
        if dip_click == Some(tick) {
            dip_approach(&mut scripts, &mut world);
        }
        if dip_click.is_some_and(|t| tick == t + 300 || tick == t + 600) {
            println!("P0 resources {:?}", world.players[0].resources);
            let buildings: Vec<u16> =
                world.units.iter().filter(|u| u.living() && u.building).map(|u| u.id.0 as u16).collect();
            for b in buildings {
                scripts.dip_check_building(&mut world, 0, b);
            }
            if print_events(tick, &mut scripts).iter().any(|e| matches!(e, MissionEvent::Diplomacy { .. })) {
                dip_follow(&mut scripts, &mut world);
            }
        }
        if units && tick % 100 == 0 {
            standstill.look(&world);
        }
        if tick % 1000 == 0 {
            print_counts(&format!("tick {tick}"), &world);
            let slots = world.units.len();
            println!("  {:.2} ms per tick, {slots} objects ever", thousand.as_secs_f64());
            thousand = std::time::Duration::ZERO;
            println!("  state {:016x}", world.state_hash());
            print_reserved(&world);
            if teams != [0; 8] {
                print_friendly_fire(&world);
            }
            if units {
                print_jobs(&world);
                print_ships(&world);
                standstill.print();
            }
        }
        if ended {
            break;
        }
    }
    print_counts("end", &world);
    println!("  state {:016x}", world.state_hash());
    if units {
        print_types(&world);
        for (i, p) in world.players.iter().enumerate().take(7) {
            println!("  P{i} resources {:?} housing {} population {}", p.resources, p.housing, p.population);
        }
    }
    let elapsed = t0.elapsed();
    println!(
        "{} ticks in {:.2?}; script instructions {}; API calls {}",
        world.tick.0,
        elapsed,
        scripts.instructions(),
        scripts.state().calls.total()
    );
    let mut parts = acr_sim::prof::take();
    parts.sort_by_key(|p| std::cmp::Reverse(p.1));
    let parts: Vec<_> = parts.iter().take(12).map(|(name, n, _)| format!("{name} {:.2}s", *n as f64 / 1e9)).collect();
    println!("time: {}", parts.join(", "));
    println!("slowest ticks ({over_frame} of 16 ms or more):");
    for (took, tick, parts) in &slowest {
        println!("  {:.1} ms @ {tick}: {parts}", took.as_secs_f64() * 1e3);
    }
    let mut calls: Vec<(&str, u64)> = scripts.state().calls.iter().collect();
    calls.sort_by_key(|c| std::cmp::Reverse(c.1));
    let top: Vec<String> =
        calls.iter().take(if units { calls.len() } else { 25 }).map(|(n, c)| format!("{n} {c}")).collect();
    println!("most called: {}", top.join(", "));
    let stubs: Vec<String> = calls
        .iter()
        .filter(|(n, _)| {
            acr_mission::api::function(n).is_some_and(|f| matches!(f.status, acr_mission::api::Status::Stub(_)))
        })
        .map(|(n, c)| format!("{n} {c}"))
        .collect();
    if !stubs.is_empty() {
        println!("stubs called: {}", stubs.join(", "));
    }
    for e in scripts.errors() {
        println!("script error: {e}");
    }
    Ok(())
}

/// `--dip-click TICK`: at TICK player 0 clicks every building of nation 7 and ten of its units
/// are put next to the first one (DipServer offers the tribe's alliance when they enter its
/// zone); 300 and 600 ticks later it clicks every building again. Each page DipServer opens is
/// printed and its links followed.
fn dip_approach(scripts: &mut Scripts, world: &mut World) {
    let buildings: Vec<(u16, i32, i32)> = world
        .units
        .iter()
        .filter(|u| u.living() && u.owner == 7 && u.building)
        .map(|u| (u.id.0 as u16, u.pos.x >> 4, u.pos.y >> 4))
        .collect();
    println!("dip-click: {} buildings of nation 7", buildings.len());
    for &(b, ..) in &buildings {
        scripts.dip_check_building(world, 0, b);
    }
    let Some(&(_, x, y)) = buildings.first() else { return };
    // Headless shortcut instead of a long walk.
    let ids: Vec<usize> = world
        .units
        .iter()
        .filter(|u| u.living() && u.owner == 0 && !u.building)
        .map(|u| u.id.0 as usize)
        .take(10)
        .collect();
    for (k, i) in ids.into_iter().enumerate() {
        world.units[i].pos.x = (x - 300 + 20 * k as i32) << 4;
        world.units[i].pos.y = (y + 300) << 4;
    }
}

/// Prints the page DipServer opened and follows its links (the first one that is not the
/// contact list each time).
fn dip_follow(scripts: &mut Scripts, world: &mut World) {
    let page = |scripts: &Scripts| {
        String::from_utf8_lossy(scripts.script_file("Dip/tmp.cml").unwrap_or_default()).into_owned()
    };
    let mut text = page(scripts);
    println!("{text}");
    for _ in 0..3 {
        let links: Vec<String> =
            text.split("{DS|").skip(1).filter_map(|r| r.split('}').next()).map(str::to_owned).collect();
        let Some(link) = links.iter().find(|l| !l.starts_with("cnlist")).or(links.first()).cloned() else {
            break;
        };
        let answer = scripts.dip_request(world, link.as_bytes());
        let names: Vec<String> = answer.iter().map(|c| String::from_utf8_lossy(&c.name).into_owned()).collect();
        println!("  request {link} -> {names:?}");
        for e in scripts.take_events() {
            println!("  {}", acr_mission::describe(&e));
        }
        text = page(scripts);
        println!("{text}");
    }
}

/// The interface texts (`GetTextByID`) in the original's file order.
fn load_strings(vfs: &mut Vfs) -> acr_formats::string_table::Texts {
    let paths: Vec<String> = vfs.list().map(|(p, _)| acr_formats::normalize_path(p)).collect();
    let mut t = acr_formats::string_table::Texts::default();
    for p in acr_formats::string_table::Texts::sources(&paths) {
        if let Ok(b) = vfs.read(&p) {
            t.add(&b);
        }
    }
    t
}

/// Loads the AI DLLs for `(nation, path)` pairs, printing failures.
fn load_ais(vfs: &mut Vfs, scripts: &mut Scripts, world: &mut World, wanted: Vec<(u8, String)>) {
    for (nation, path) in wanted {
        let r = vfs.read(&path).map_err(|e| e.to_string()).and_then(|b| scripts.load_ai(world, nation, &b, &path));
        match r {
            Ok(()) => println!("AI for nation {nation}: {path}"),
            Err(e) => println!("AI for nation {nation} ({path}): {e}"),
        }
    }
}

fn print_events(tick: u64, scripts: &mut Scripts) -> Vec<MissionEvent> {
    let events = scripts.take_events();
    for e in &events {
        println!("[{tick:>6}] {}", acr_mission::describe(e));
    }
    for line in scripts.take_trace() {
        println!("[{tick:>6}]   {line}");
    }
    events
}

/// Object types per player.
fn print_types(world: &World) {
    for p in 0..8u8 {
        let mut kinds: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
        for u in world.units.iter().filter(|u| u.living() && u.owner == p) {
            *kinds.entry(&world.catalog.get(u.kind).id).or_default() += 1;
        }
        if !kinds.is_empty() {
            let list: Vec<String> = kinds.iter().map(|(k, n)| format!("{k} {n}")).collect();
            println!("  P{p}: {}", list.join(", "));
        }
    }
}

/// Units per player: alive units and buildings.
fn print_counts(label: &str, world: &World) {
    let mut parts = Vec::new();
    for p in 0..8u8 {
        let units = world.units.iter().filter(|u| u.living() && u.owner == p && !u.building).count();
        let buildings = world.units.iter().filter(|u| u.living() && u.owner == p && u.building).count();
        if units + buildings > 0 {
            parts.push(format!("P{p} {units}u/{buildings}b"));
        }
    }
    println!("  {label}: {}", parts.join("  "));
}

/// Cells of the occupancy grid no unit stands on (they block the way for good), and cells
/// units stand on without having them.
fn print_reserved(world: &acr_sim::World) {
    let want = world.reserved();
    let (mut orphaned, mut missing) = (0, 0);
    for y in 0..want.height {
        for x in 0..want.width {
            match (world.occupancy.check_pt(x, y), want.check_pt(x, y)) {
                (true, false) => orphaned += 1,
                (false, true) => missing += 1,
                _ => {}
            }
        }
    }
    println!("  reserved cells: {orphaned} without a unit, {missing} missing");
}

/// The computer players' ships: fleets as `ships@area` (`*`: fighting, `~`: under way) and
/// landings as `passengers/phase`.
fn print_ships(world: &World) {
    use acr_sim::formation::BOrder;
    for p in 0..8u8 {
        let brigades = || world.brigades.iter().filter(move |b| b.alive && b.owner == p);
        let orders = brigades().filter_map(|b| match b.orders.last()? {
            BOrder::Fleet(f) => {
                let state = match (f.target, &f.leg) {
                    (Some(_), _) => "*",
                    (None, Some(_)) => "~",
                    _ => "",
                };
                Some(format!("{}@{}{state}", b.members.len(), f.area))
            }
            BOrder::Diversion(d) => Some(format!("landing {}/{}", d.units.len(), d.phase)),
            _ => None,
        });
        let list: Vec<String> = orders.collect();
        if !list.is_empty() {
            println!("  P{p} ships: {}", list.join(", "));
        }
    }
}

/// Units with orders to attack an ally (`--teams`, every 1000 ticks), by nation.
fn print_friendly_fire(world: &World) {
    use acr_sim::world::Order;
    let mut attackers = [0; 8];
    // Priests and shamans have an attack order on the friend they heal.
    let fighters = world.living().filter(|u| u.owner != 7 && world.catalog.get(u.kind).role.healer.is_none());
    for u in fighters {
        let ally = |o: &Order| match o {
            Order::Attack { target, .. } => world.unit(*target).is_some_and(|t| t.owner != u.owner && !u.hostile(t)),
            _ => false,
        };
        attackers[usize::from(u.owner) & 7] += u32::from(u.orders.iter().any(ally));
    }
    println!("  units attacking allies: {attackers:?}");
}

/// What each player's peasants are doing (`--units`, every 1000 ticks).
fn print_jobs(world: &World) {
    for (p, pl) in world.players.iter().enumerate() {
        if world.living().any(|u| usize::from(u.owner) == p && !u.building) {
            println!("    P{p} resources {:?}", pl.resources);
        }
    }
    use acr_sim::world::Order;
    for p in 0..7u8 {
        let mut jobs: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        for u in world.units.iter().filter(|u| u.living() && u.owner == p && world.catalog.get(u.kind).peasant) {
            let job = match (u.inside_of, u.orders.last()) {
                (Some(b), _) => format!("in {}", world.catalog.get(world.units[b.0 as usize].kind).id),
                (None, None) => "idle".to_owned(),
                (None, Some(Order::Gather { kind, .. })) => format!("gather {kind}"),
                (None, Some(Order::Build { .. })) => "build".to_owned(),
                (None, Some(Order::Enter { building, .. })) => {
                    format!("to {}", world.catalog.get(world.units[building.0 as usize].kind).id)
                }
                (None, Some(Order::SendTo { .. } | Order::SmartSendTo { .. })) => "move".to_owned(),
                (None, Some(o)) => format!("{o:?}").split([' ', '{', '(']).next().unwrap_or("?").to_owned(),
            };
            *jobs.entry(job).or_default() += 1;
        }
        if !jobs.is_empty() {
            let parts: Vec<String> = jobs.iter().map(|(j, n)| format!("{j} {n}")).collect();
            println!("    P{p} peasants: {}", parts.join(", "));
        }
        // Unfinished buildings: stage, life and the peasants working on them.
        let mut sites: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
        for u in world.living().filter(|u| u.building && u.owner == p && u.stage < world.max_stage(u)) {
            let busy = world
                .living()
                .filter(|b| b.orders.iter().any(|o| matches!(o, Order::Build { target, .. } if *target == u.id)));
            let site = format!("{}/{} ({} builders)", u.stage, world.max_stage(u), busy.count());
            sites.entry(world.catalog.get(u.kind).id.clone()).or_default().push(site);
        }
        for (id, s) in &sites {
            println!("    P{p} building {id}: {}", s.join(", "));
        }
    }
}

/// Units that are sent somewhere but stay where they are (`--units`): every 100 ticks those
/// whose running order is a move and that got less than 32 px further since the last look.
#[derive(Default)]
struct Standstill {
    at: Vec<acr_sim::Pos>,
    moving: [u32; 8],
    stuck: [u32; 8],
}

impl Standstill {
    fn look(&mut self, world: &World) {
        use acr_sim::world::Order;
        for (u, last) in world.units.iter().zip(&self.at) {
            let sent = matches!(u.orders.last(), Some(Order::SendTo { .. } | Order::SmartSendTo { .. }));
            if !sent || !u.active() || u.building {
                continue;
            }
            let p = usize::from(u.owner & 7);
            self.moving[p] += 1;
            let (dx, dy) = (u.pos.x - last.x, u.pos.y - last.y);
            self.stuck[p] += u32::from(dx.abs().max(dy.abs()) < 32 << 4);
        }
        self.at = world.units.iter().map(|u| u.pos).collect();
    }

    /// Prints the looks since the last call and starts over.
    fn print(&mut self) {
        let parts: Vec<_> = (0..8)
            .filter(|&p| self.moving[p] > 0)
            .map(|p| format!("P{p} {} of {}", self.stuck[p], self.moving[p]))
            .collect();
        println!("  sent but not getting on (looks of 100 ticks): {}", parts.join(", "));
        (self.moving, self.stuck) = ([0; 8], [0; 8]);
    }
}

/// Prints the coverage table of `docs/script-runtime.md`.
fn mission_api() -> Result<()> {
    use acr_mission::api::{Status, functions};
    let all: Vec<_> = functions().collect();
    let count = |f: fn(&Status) -> bool| all.iter().filter(|a| f(&a.status)).count();
    println!(
        "{} functions: {} done, {} partial, {} stubbed\n",
        all.len(),
        count(|s| matches!(s, Status::Done)),
        count(|s| matches!(s, Status::Partial(_))),
        count(|s| matches!(s, Status::Stub(_)))
    );
    println!("| function | original | status | notes |\n|---|---|---|---|");
    for f in all {
        let (status, note) = match f.status {
            Status::Done => ("done", ""),
            Status::Partial(n) => ("partial", n),
            Status::Stub(n) => ("stub", n),
        };
        let addr = if f.original == 0 { "DipServer".to_owned() } else { format!("{:#x}", f.original) };
        println!("| `{}` | {addr} | {status} | {note} |", f.name);
    }
    Ok(())
}
