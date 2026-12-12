# New nations (ACR's own)

The original game has no way to add a nation without editing its archives. ACR derives
new nations at start from a short *recipe* in `assets/nations/` and the player's own game
data, so no original file is stored in the repository.

```text
ID       SWEDEN     // nation id (NATIONS.LST, text keys)
NAME     Sweden     // one-word English name; also names the AI DLL copy
SUFFIX   SW         // suffix of the new type ids: EngMus(SW)
TEMPLATE HO         // suffix of the template nation in NATIONS.LST
MENU     Schweden   // name in the nation menus
```

`acr_formats::nation_recipe::derive` builds an in-memory VFS layer
(`Vfs::mount_memory`) from the template:

| file | what it gets | why (original) |
|---|---|---|
| `NATIONS.LST` | the new line at the end of the first block | only the first block is loaded (0x60e4a0 → 0x60e7f0) |
| `<ID>.NDS` | the template's nation file, `(HO)` → `(SW)` | members name their `.MD`, so units and graphics are shared |
| `TEXT\NATIONS.TXT` | `#<ID> <MENU>` before `#NEUTRAL` | the menus list the lines before `#NEUTRAL` |
| `AI\AI.DAT` | the template's row renamed | random map nations and their start peasant |
| `Data\Start*.dat` | the template's `#<peasant>` block renamed | start units (0x452080) |
| `AI\<NAME>.dll` | the template's AI DLL, `(HO)` → `(SW)` in its strings | `RegisterUnitType`/`RegisterUpgrade` take full ids; the suffix keeps the string length |
| `TEXT\ACR_<ID>.TXT` | `<ID>.0 AI\<NAME>.dll` | `LoadAIDLL` (0x5b4a60) reads the DLL path from `GetTextByID("<ID>.0")` |

The random map menu matches `TEXT\NATIONS.TXT` ids to the first word of the `AI\AI.DAT`
rows (`acr_game::random_map::ai_nations`), so a nation added to both files is playable.

The desktop game mounts every built-in recipe whose template is installed
(`NativeAssets::open`); recipes whose template is missing (New Sweden on American Conquest
1.46, which has no Holland) are skipped with a log line.

Check a recipe against real data:
`ACR_GAME_DIR=<game folder> cargo test -p acr-formats -- --ignored derives_from_game_data`.

Not done yet: own unit statistics and names (needs cloned `.MD` files with new `NAME`s and
`NMLIST.TXT` entries), own flag/colours, missions, the editor's nation list.
