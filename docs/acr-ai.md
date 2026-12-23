# ACR's additions for computer players

Not in the original game; both only touch random maps.

## Areas for generated random maps (`acr_sim::areas`)

The original saves its random maps with the `TOP1`/`TOPW` tables it computed; ACR's
generator writes none. Without land areas `aiplace::search` finds no building site and the
AI DLLs' area functions (`CreateFarmList`, `GetTopZone`, `GetNZones`, ...) see an empty
map, so the computer players never grew past their town centre. `World::add_missing_areas`
builds tables of the same shape (64 px cells, areas cut from 13 × 13-cell blocks, links
between touching areas with the centre distance, all-pairs next hop and distance) from the
lock maps, and looks for the islands and coast places again, which are numbered by them (else no
computer player ever lands anywhere); the game puts them in the world and in the map the scripts
read. The algorithm is ACR's own.

The block side is 13, not 14: the tower search (`SearchTowerPlace`, Fight Back 0x44118a)
skips the city's own area (its distance is 0xFFFF) and takes an area only while its
distance is under 14 beyond the farthest one taken so far. The original's areas are
irregular, with links of 11..41 (about a third under 14, link = centre distance + 0..4);
14-cell blocks gave open land only links of 14, so the computer players never placed a
blockhouse or tower and kept proposing it (Spain's `EngBlg` 190 times in 25 minutes).

Related fix: `TakeResources` ('TRES', 0x5773e1) and `IsResourceEnabled` probe with
`DetermineResource` (0x4d3ef0), which includes fields and carcasses; ACR probed the static
sources only, so AI peasants never farmed.

Check: `acr mission-run <game> "RN1 3281 100000 00000051 5002010.m3d" --ai --dip --ticks 8000`.

## Battle AI (`acr_sim::battle_ai`)

`World::battle_ai` holds a bit per nation; the game sets it for the computer players of a
random map (the driver: `{"cmd": "battle_ai", "mask": 2}`). Every 8 ticks per unit (each
tick handles the units whose index is the tick modulo 8, so a large army costs the same
every tick instead of every eighth), for free soldiers of those nations (not in a
formation):

- a shooter (an attack with a weapon reaching 300 px or more) steps back 220 px when an
  enemy melee soldier is inside its minimum shooting range, or within 140 px while it
  reloads;
- an idle soldier attacks the nearest enemy within 600 px that attacks one of its side's
  units, else the nearest enemy soldier within 700 px.

Inspired by the behaviour the "American Conquest Remaster" changelog describes (no code of
it is used).
