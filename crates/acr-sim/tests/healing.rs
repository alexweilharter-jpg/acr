//! Priests and shamans heal wounded friends, and men go for undefended things they can capture:
//! `docs/simulation.md`, "Healing" and "Capture".

use std::sync::Arc;

use acr_formats::defs::UnitDef;
use acr_sim::catalog::{Catalog, ObjectType, TypeId};
use acr_sim::formation::Formations;
use acr_sim::map::MapGrid;
use acr_sim::world::{EntityId, World};
use acr_sim::{Command, Pos};

const MAN: &str = "NAME Man\r\nUSERLC 0 G SHADOW 0 0\r\n#STAND 9 1 0 0\r\n@MOTION_L 9 0 0 9\r\n@MOTION_R 9 0 10 19\r\n\
    #PSTAND 9 1 0 0\r\n#PSTAND1 9 1 0 0\r\n@ATTACK 9 0 0 19\r\n@ATTACK1 9 0 0 19\r\n@PATTACK 9 0 0 3\r\n\
    @UATTACK 9 0 3 0\r\n@PATTACK1 9 0 0 3\r\n@UATTACK1 9 0 3 0\r\nSETACTIVEPOINT #ATTACK 10 0 0\r\n\
    SETACTIVEPOINT #ATTACK1 10 0 0\r\nLIFE 300\r\nGEOMETRY 1 10 40\r\nMATHERIAL 1 BODY\r\nCANKILL 1 BODY\r\n";

struct Kinds {
    soldier: TypeId,
    priest: TypeId,
    shaman: TypeId,
    mine: TypeId,
}

fn setup() -> (World, Kinds) {
    let mut c = Catalog::new();
    let mut add = |id: &str, def: String| c.add(ObjectType::from_def(id, &UnitDef::parse(def.as_bytes())));
    let hand = "WEAPONKIND 0 MECH\r\nATTACK_RADIUS 0 0 80\r\nDET_RADIUS 0 0 900\r\nATTACK_PAUSE 0 1\r\n";
    let soldier = add("Sol(EN)", format!("{MAN}{hand}DAMAGE 0 10\r\nSEARCH_ENEMY_RADIUS 600\r\n[END]\r\n"));
    let priest = add(
        "Pri(EN)",
        format!(
            "{MAN}DAMAGE 0 50\r\nWEAPONKIND 0 MEDIK\r\nATTACK_RADIUS 0 45 300\r\nDET_RADIUS 0 0 7000\r\n\
             ATTACK_PAUSE 0 1\r\nSEARCH_ENEMY_RADIUS 1000\r\nPRIEST\r\n[END]\r\n"
        ),
    );
    let shaman = add(
        "Sha(EN)",
        format!(
            "{MAN}{hand}DAMAGE 0 40\r\nDAMAGE 1 25\r\nWEAPONKIND 1 MEDIK\r\nATTACK_RADIUS 1 80 300\r\n\
             DET_RADIUS 1 0 7000\r\nATTACK_PAUSE 1 1\r\nSEARCH_ENEMY_RADIUS 400\r\nSHAMAN\r\n[END]\r\n"
        ),
    );
    let mine = add(
        "Min(EN)",
        "NAME Min\r\nBUILDING\r\nLIFE 1000\r\nLOCATION 0 0 64 64\r\nBUILDSTAGES 10\r\nMATHERIAL 1 BUILDING\r\n\
         CAPTURE\r\n[END]\r\n"
            .to_owned(),
    );
    let w = World::new(Arc::new(MapGrid::open(1)), Arc::new(c), Arc::new(Formations::default()));
    (w, Kinds { soldier, priest, shaman, mine })
}

fn life(w: &World, id: EntityId) -> i32 {
    w.units[id.0 as usize].life
}

fn hurt(w: &mut World, id: EntityId, life: i32) {
    w.units[id.0 as usize].life = life;
}

#[test]
fn a_priest_heals_friends_and_leaves_enemies_alone() {
    let (mut w, k) = setup();
    let priest = w.spawn(k.priest, 0, Pos::from_pixels(2000, 2000), 0);
    let friend = w.spawn(k.soldier, 0, Pos::from_pixels(2500, 2000), 0);
    let enemy = w.spawn(k.soldier, 1, Pos::from_pixels(2000, 2900), 0);
    for u in [friend, enemy] {
        w.units[u.0 as usize].no_search_victim = true;
        hurt(&mut w, u, 60);
    }
    w.units[friend.0 as usize].burning = true;
    // The order to hold fire does not stop him, and he takes none to attack.
    w.step(&[Command::HoldFire { player: 0, units: vec![priest], hold: true }]);
    w.step(&[Command::Attack { player: 0, units: vec![priest], target: enemy }]);
    assert_ne!(w.units[priest.0 as usize].target(), Some(enemy), "a priest attacks nobody");
    let mut lives = vec![life(&w, friend)];
    for _ in 0..3000 {
        w.step(&[]);
        let l = life(&w, friend);
        if l > *lives.last().unwrap() {
            lives.push(l);
        }
    }
    // Fire damage aside, every blow adds the 50 of his first attack, up to the full life.
    assert!(lives.windows(2).all(|p| p[1] - p[0] <= 50) && lives.len() > 5, "{lives:?}");
    assert_eq!(life(&w, friend), 300);
    assert!(!w.units[friend.0 as usize].burning);
    assert_eq!(life(&w, enemy), 60, "neither healed nor hurt");
    assert!(w.units[priest.0 as usize].orders.is_empty(), "nobody left to heal");
}

#[test]
fn a_shaman_heals_friends_and_fights_hand_to_hand() {
    let (mut w, k) = setup();
    let shaman = w.spawn(k.shaman, 0, Pos::from_pixels(2000, 2000), 0);
    let friend = w.spawn(k.soldier, 0, Pos::from_pixels(2200, 2000), 0);
    hurt(&mut w, friend, 100);
    for _ in 0..3000 {
        w.step(&[]);
    }
    assert_eq!(life(&w, friend), 300);
    // 200 px away, within reach of his second attack: he has to come close all the same.
    let start = w.units[shaman.0 as usize].pos;
    let enemy = w.spawn(k.soldier, 1, Pos::new(start.x, start.y + (200 << 4)), 0);
    w.units[enemy.0 as usize].no_search_victim = true;
    w.step(&[Command::Attack { player: 0, units: vec![shaman], target: enemy }]);
    let mut first = None;
    for _ in 0..600 {
        w.step(&[]);
        if first.is_none() && life(&w, enemy) < 300 {
            let (a, b) = (w.units[shaman.0 as usize].pos, w.units[enemy.0 as usize].pos);
            first = Some((300 - life(&w, enemy), acr_sim::trig::norma(a.x - b.x, a.y - b.y) >> 4));
        }
    }
    let (damage, distance) = first.expect("he struck the enemy");
    assert!(damage == 40 && distance <= 80, "{damage} from {distance} px");
}

/// `SearchEnemyInCell` mode 2: a soldier whose weapon cannot hurt a building walks to an enemy's
/// undefended mine by himself and takes it; one with a guard beside it is left alone.
#[test]
fn soldiers_take_an_undefended_mine_by_themselves() {
    let (mut w, k) = setup();
    let mine = w.spawn(k.mine, 1, Pos::from_pixels(2500, 2000), 0);
    let soldier = w.spawn(k.soldier, 0, Pos::from_pixels(2000, 2000), 0);
    let guarded = w.spawn(k.mine, 1, Pos::from_pixels(2500, 6000), 0);
    let guard = w.spawn(k.soldier, 1, Pos::from_pixels(2900, 6000), 0);
    let idle = w.spawn(k.soldier, 0, Pos::from_pixels(2000, 6000), 0);
    w.units[guard.0 as usize].no_search_victim = true;
    for _ in 0..600 {
        w.step(&[]);
    }
    assert_eq!(w.units[mine.0 as usize].owner, 0, "the soldier is at {:?}", w.units[soldier.0 as usize].pos.pixels());
    assert_eq!(w.units[guarded.0 as usize].owner, 1);
    assert_eq!(w.units[idle.0 as usize].pos.pixels(), (2000, 6000));
}
