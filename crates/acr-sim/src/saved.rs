//! The world in a savegame: its changing state, to be put back on the freshly started game.
//!
//! What a map or the game's definitions determine (catalog, formations, heights, areas, map
//! objects and the lists derived from them) is not stored: loading starts the game like a new
//! one and [`SavedWorld::restore`] takes those parts from there. The rest are the fields of
//! [`World`] and the lock maps, which buildings change.
//!
//! The types derive serde's traits and a savegame stores their field names, so saves outlive
//! new builds: a new field needs `#[serde(default)]`, fields that are gone are ignored. A save
//! that no longer reads falls back to the replay of its commands.

use std::borrow::Cow;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::map::LockMap;
use crate::world::World;

/// [`World`]'s state as a savegame stores it.
#[derive(Debug, Serialize, Deserialize)]
pub struct SavedWorld<'a> {
    /// The ids of the unit types in catalog order: [`crate::TypeId`]s are positions in it.
    types: Vec<Cow<'a, str>>,
    land: Cow<'a, LockMap>,
    water: Cow<'a, LockMap>,
    /// How many map objects the map had, as a check that it is the same map.
    objects: usize,
    world: Cow<'a, World>,
}

impl<'a> SavedWorld<'a> {
    pub fn new(world: &'a World) -> Self {
        Self {
            types: world.catalog.iter().map(|(_, t)| Cow::Borrowed(t.id.as_str())).collect(),
            land: Cow::Borrowed(&world.map.land),
            water: Cow::Borrowed(&world.map.water),
            objects: world.objects.len(),
            world: Cow::Borrowed(world),
        }
    }

    /// The saved world on the static parts of `fresh`, the same game just started. Fails if
    /// the game data or the map are not those of the save.
    pub fn restore(self, fresh: &World) -> Result<World, String> {
        let same = |a: &LockMap, b: &LockMap| (a.width, a.height) == (b.width, b.height);
        if !fresh.catalog.iter().map(|(_, t)| t.id.as_str()).eq(self.types.iter().map(Cow::as_ref)) {
            return Err("the unit types differ".into());
        }
        if self.objects != fresh.objects.len()
            || !same(&self.land, &fresh.map.land)
            || !same(&self.water, &fresh.map.water)
        {
            return Err("the map differs".into());
        }
        let mut world = self.world.into_owned();
        world.catalog = fresh.catalog.clone();
        world.formations = fresh.formations.clone();
        world.objects = fresh.objects.clone();
        world.deposits = fresh.deposits.clone();
        world.sources = fresh.sources.clone();
        world.sprite_kinds = fresh.sprite_kinds.clone();
        world.spacing = fresh.spacing.clone();
        world.spacing_index = fresh.spacing_index.clone();
        world.shapes = fresh.shapes.clone();
        world.map = fresh.map.clone();
        let map = Arc::make_mut(&mut world.map);
        map.land = self.land.into_owned();
        map.water = self.water.into_owned();
        Ok(world)
    }
}

/// Serde for arrays longer than the 32 elements it handles itself (`#[serde(with = ...)]`).
pub mod array {
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer, T: Serialize, const N: usize>(a: &[T; N], s: S) -> Result<S::Ok, S::Error> {
        a.as_slice().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de>, const N: usize>(
        d: D,
    ) -> Result<[T; N], D::Error> {
        let values = Vec::<T>::deserialize(d)?;
        let n = values.len();
        values.try_into().map_err(|_| D::Error::custom(format!("{n} elements instead of {N}")))
    }
}
