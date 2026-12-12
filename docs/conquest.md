# Conquest mode (ACR's own, stage 1)

Not in the original game; nothing follows `dmcr.exe`. Code: `crates/acr-game/src/conquest.rs`,
battles in `acr_missions.rs` (`AcrMission::Conquest`).

- Eight provinces of north-eastern America around 1755, four factions: Britain (player),
  France, Iroquois, Hurons (France and the Hurons are allies).
- The single missions list shows one entry "Eroberung: <Provinz> angreifen (a gegen d)" per
  possible attack. The attacker takes all regiments but one; a regiment is 6 soldiers, at most
  10 regiments per province and battle.
- The battle is a green field with a hill on the defender's side; the computer attack-moves
  every 200 ticks and ACR's battle AI (`docs/acr-ai.md`) leads its soldiers. A side is beaten
  when it has no living units. Leaving the battle counts as a defeat.
- Afterwards the survivors (rounded up to regiments) hold the province, the computer factions
  attack weaker neighbours (resolved without a battle), every province gains a regiment.
- The campaign is stored with the player profile as `Players\<name>-Eroberung.txt`; a won or
  lost campaign starts again.
