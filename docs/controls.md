# Controls

ACR has two in-game control schemes:

- **Original**: the keys and mouse of American Conquest 1.46, unchanged.
- **Modern** (the default in this fork): wheel zoom, drag panning, W/A/S/D and a few conveniences on top of
  the original controls.

Choose the scheme in the options, in the main menu or in the game menu: the combo box beside
the heading *Spieloptionen*.

| Line | Scheme | Edge scrolling |
|---|---|---|
| Steuerung: Original | original | on |
| Steuerung: Modern | modern | on |
| Steuerung: Modern, Rand aus | modern | off |

The choice is stored with the other options when you press OK: in
`%LOCALAPPDATA%\ACR\settings.txt` on the desktop (or the folder `ACR_SETTINGS_DIR` names),
in the browser's `localStorage` entry `acr-settings` on the web. The scroll speed slider
(*Scrolltempo*) also sets how fast the keys pan in the modern scheme.

For phones, `top_bar=touch` in `settings.txt` (the default on Android, `classic` elsewhere;
not on an options page) replaces the top bar by two plaques of the classic bar at the top right (touch
targets of at least 40 dp): **M** opens the M drop-down with finger-sized rows (game menu, surrender, ...), the gold plaque shows or hides the six resource amounts
(tap again to close). Taps elsewhere along the top edge reach the map ([ui.md](ui.md)).

The game menu's *Spieleinstellungen* has five more pages ("Weitere Optionen »"): blood and
decay, how long the dead lie, whether craters and blood stay (*Schlachtfeldspuren*); the 3D
graphics; and ACR's optional rules on two pages (from the next battle) ([ui.md](ui.md)).

How the original's keys work inside is described in [ui.md](ui.md#keys-0x4a30e8-and-scrolling-0x4c5910).

## Mouse

| Action | Original | Modern |
|---|---|---|
| Select a unit or building | left click | left click (also Ctrl + left click) |
| Select with a rectangle | left drag | left drag |
| Add to the selection | Shift + click or drag | Shift + click or drag |
| Take out of the selection | – | **Ctrl + click** on a selected unit (its whole formation), or on a type or formation icon of the selection panel |
| Pick formations in the army list (top left) | click selects it, Shift + click adds it | click selects one (the anchor), **Ctrl + click** toggles one, **Shift + click** the range from the anchor, **Ctrl + Shift + click** adds the range |
| Select all units of that type on the screen | double click (Shift adds) | double click (Shift adds) |
| Move, attack, gather, enter, repair (context order) | right click | right click |
| Move and face a direction | right drag (more than 30 map pixels) | right drag |
| Rally point (only buildings selected) | right click | right click |
| Leave the build or rally point mode | right click | right click |
| Bombard the ground with cannons (not in missions) | the attack-ground icon, then a left or right click on the map | the same |
| Zoom in and out | – (key L: 4× zoomed-out view) | **mouse wheel**, about the point under the cursor, 0.5× to 2× |
| Pan by grabbing the map | – | **Ctrl + left drag** or **middle drag** |
| Turn and tilt the free camera (`camera=free`, ACR) | – (keys `,` `.` Page Up/Down) | **Shift + right drag**: right turns like `.`, up tilts like Page Up (0.29° per window pixel); the keys work as well |
| Scroll at the window edge | cursor within 6 px of the edge | the same, or off ("Rand aus") |
| Centre the view | left click or drag on the minimap | the same |
| Order to a point on the minimap | right click on the minimap | the same |

The army list at the top left (the `ORDERS_LIST` icon opens it, docs/ui.md) picks like a
file list with the modern controls (`InGame::army_pick`, `panel_pick` in
`ingame/controls.rs`): a plain click selects that formation alone and makes it the anchor;
Ctrl + click puts a formation in or out of the selection and moves the anchor there;
Shift + click selects the formations from the anchor to the clicked one in the list's
order (slot order, the numbers on the icons); Ctrl + Shift + click adds that range. Plain
and Shift + click start a new selection; with Ctrl the free units and other selected
objects stay. The picked formations have the yellow frame. A move order then sends them as
a group (`group_move`, on by default with the modern controls; docs/simulation.md "Group
moves"), each to its own place. The original (0x6064b0) selects on a click and adds with
Shift.

Ctrl + left click without moving on a unit that is selected takes it out of the selection:
a free unit alone, a formation member with its whole formation (officer and drummer too)
and the formations grouped with it. So with horsemen and infantry selected, Ctrl + click on
a horseman drops that horseman, and Ctrl + click on the horsemen's icon in the selection
panel drops all of them. On the panel, a type icon stands for the selected free units of
that type, a formation icon for that formation's members. Anywhere else (no selected unit hit, or while placing a building, a rally point,
a patrol point or an attack-ground point) Ctrl + left click does exactly what a plain left
click does: it selects, places a building or sets a rally point. Shift + Ctrl + click is a
plain Shift + click. In the original, Ctrl changes nothing about
selection, so the modern scheme only takes Ctrl + left *drag* (a rectangle selection in the
original) for panning. Ctrl + right click keeps its meaning (no repair order). A drag only
pans once the cursor has moved more than 4 pixels. Over the interface (minimap, icons,
panels) the left button works as always, also with Ctrl. Over an open side panel (keys U and I)
or the diplomacy page the wheel scrolls that page, with the classic controls too. The wheel does nothing in the
4× zoomed-out view of key L; leaving that view returns to the wheel's zoom.

## Keys

| Action | Original | Modern |
|---|---|---|
| Scroll | arrow keys (speed 4) | arrow keys and **W/A/S/D**, at the *Scrolltempo* speed, the same on the screen at any zoom |
| Store control group | Ctrl + 0..9 | Ctrl + 0..9 |
| Recall control group | 0..9 | 0..9; **pressed twice** quickly (0.5 s): also centre the view on the group |
| Add control group to the selection | Shift + 0..9 | Shift + 0..9 |
| Jump to the next selected unit | Space | Space |
| Kill the selected own units (buildings: set on fire) | Delete | Delete |
| Centre the view on the selection | – | **Home** |
| Select all own troops (no buildings) | – | **Ctrl + A** |
| Leave the build, rally point or attack-ground mode | Escape | Escape |
| Game menu | F12, Escape (ACR) | F12, Escape when nothing is to be cancelled |
| Cancel a drag (rectangle, facing arrow, pan) | – | **Escape** (the rectangle restores the previous selection) |
| Life bars | Tab | Tab |
| Pause | Pause | Pause, **Ctrl + Space, P** (see below) |
| Mission objectives | F1 | F1 |
| Diplomacy panel | F8 | F8 |
| Unit panel | U | U |
| Game info panel | I | I |
| Minimap size | M | M |
| Inaccessible areas | Q | Q |
| Transparent buildings | O | O |
| 4× zoomed-out view | L | L |
| Slow/fast game mode | Ctrl + D (no effect: the simulation has one mode) | Ctrl + D |
| Command and production icons | letters, see below | the same, but **Alt + W/A/S/D** for W, A, S, D |
| Mortars (rule `mortars`): set a zone, clear the zones, fire on/off | the icons (ui.md "Mortar buttons") | the icons, or **Alt + Z**, **Alt + X**, **Alt + F** |
| Fullscreen (ACR) | F11, Alt + Enter | F11, Alt + Enter |

**Ctrl + A** (modern) selects every own unit that takes orders: living, not a building,
not inside a building, not out of the fight; formations come whole. The original binds no
Ctrl + A (`Keyboard.dat` has no modifier entries, and the A pan key passes Ctrl + A on),
so the original scheme ignores it. A move of such a selection sends every formation under
the `group_move` rule, which is on by default with the modern controls (docs/simulation.md
"Group moves": the original sends at most 32 formations).

Escape in the modern scheme first leaves a build or rally point mode, then cancels a drag
in progress, and only then opens the game menu.

**Delete** kills the selected own objects at once, without asking, as in the original
(pseudo key 0xc8, network command 0x21, `KillSelected` 0x4dc83c; ACR's `Command::Destruct`):
units die with their death animation and leave a corpse, a finished building of a
`SLOWDEATH` type drops to 1999 life and burns down, other buildings collapse. It works in
both schemes and in the editor.

### What can be selected

Only living, fighting units: a dying man or a corpse is never picked by a click, a
rectangle, a double click, a recalled control group or a formation icon, and a selected
unit leaves the selection the tick it starts to die (the original's `Die` takes it out of
selection and formation at once). Under the hit-locations rule a man out of the fight (a
crawler with a leg gone, or a man without a working arm) cannot be selected either and
leaves the selection: he takes no orders anyway and drags himself away from the enemy. The
original has no such men. A man only knocked down gets up again and stays selectable. The
same rule gives the soldier counts on the formation icons (selection panel and army list):
they drop the moment a soldier dies or goes out of the fight, not when his corpse vanishes.

### Leader chords (modern)

In the modern scheme, **Ctrl + Space** followed by a letter (within 2 s) does what one of the
original's special keys does, so no Pause or function key is needed. Ctrl + Space shows the
letters on the message list; any other key ends the chord unused, and Ctrl or Shift pressed
on the way keep it. The original keys work as before.

| Chord | Does | Original key |
|---|---|---|
| Ctrl + Space, P | pause or go on | Pause |
| Ctrl + Space, M | game menu | F12 |
| Ctrl + Space, O | mission objectives | F1 |
| Ctrl + Space, D | diplomacy panel | F8 |
| Ctrl + Space, L | life bars | Tab |
| Ctrl + Space, F | fullscreen | F11 |
| Ctrl + Space, N | jump to the next selected unit | Space |
| Ctrl + Space, C | free camera on or off (ACR) | none |
| Ctrl + Space, R | performance snapshot: "Leistungsdaten gespeichert" (ACR, [testing.md](testing.md#performance-recorder)) | none |

**Ctrl + Space, C** switches the free camera (`camera=free`, [rendering-3d.md](rendering-3d.md#settings))
for the running battle and says so on the message list with its mouse and keys ("Freie
Kamera: Umschalt + rechts ziehen dreht und neigt; , und . drehen, Bild auf/ab neigen, Ende
Grundstellung"). Under the free camera **Shift + right drag** on the map orbits it (the
drag gives no order; a right drag without Shift still moves and faces the selection, and
with the original controls Shift + right drag is a plain right drag); settings.txt keeps
its value, and OK in the game options sets the camera back to it. The view keeps its
centre both ways (the free camera turns about the ground point in the window's middle), and
the turn and tilt stay from the last time. It works with models on or off. C was chosen
because O (the letter a user may expect for "orbit") is the mission objectives.

### Keys the modern scheme takes

W, A, S and D are command and production letters in the original (see below: S is
`Stand_Ground_ON`, D `Attack_OFF`, and the production keys of the nation files use W 30
times, A 8 times). The modern scheme deliberately uses them for panning and moves these icon keys to
**Alt + W/A/S/D**; `Keyboard.dat` has no Alt entries, so nothing else moves. Ctrl + W/A/S/D
keep their original meaning. With the mortars rule and mortars selected, Alt + Z, Alt + X
and Alt + F press the mortar icons (also no `Keyboard.dat` entries). No other key changes: Home, the middle button and the wheel
are unused by the original game screen, and the double tap of a digit still recalls the
group first.

## Icon letters (`Data\Keyboard.dat`)

A letter presses the shown icon of that name (`[CTRL|ALT|SHIFT] KEY : ICON`; all entries of
1.46 are without modifiers). Several icons share a letter; the one shown wins. Production
icons also take the key of their `[FIXED_PRODUCE]` entry in the nation files (`.NDS`); that
key comes first.

| Key | Commands | Buildings | Units |
|---|---|---|---|
| T | `Arm_attack_ON` | `B_Skl` | `U_IncTrb`, `U_IroTam`, `U_AtcMet` |
| Y | `Arm_attack_OFF` | `B_Mel`, `B_SiuMel`, the mills' gather icons | `U_*Lut` (archers of the nations) |
| C | `Cancel` | `B_Cen` (town centre) | |
| S | `Stand_Ground_ON` | `B_Do2` | `U_FrnS15`, `U_SpnS15`, `U_IncPra`, `U_HurS15`, `U_IroStr`, `U_DelS15`, `U_PueS15`, `U_SiuKStr`, `U_SpnD17`, `U_EngD17`, `U_FrnD17` |
| V | `Stand_Ground_OFF` | | |
| D | `Attack_OFF` | `B_Do1` | `U_SpnD18`, `U_EngD18`, `U_FrnD18`, `U_UsaD18` |
| E | `Attack_ON` | `B_Pst` | `U_*Sha` (the nations' shamans and priests) |
| G | `Guard_ON`/`OFF`, `Make_Group_Formation_ON`/`OFF` | | |
| P | `Patrol` | | `U_SpnAlb`, `U_*Pik` (pikemen) |
| J | `Dismiss_Formation` | `B_Kuz` | |
| R | `Formation_Square`, `Formation_Kavalery_Klin` | | `U_SpnRei` |
| K | `Formation_Kare`, `Formation_Kavalery_C` | `B_Kre2` | |
| Z | `Formation_Line`, `Formation_Kavalery_Line` | | `U_SpnM18`, `U_UsaM18`, `U_FrnM18`, `U_EngM18` |
| F | `Add_Formation` | `B_Ver` | |
| B | | `B_Kre`, `B_Kaz` | |
| N | | `B_Rud`, `SpnRud(MA)Inside` | `U_SpnMus`, `U_FrnS17`, `U_EngMus` |
| H | | `B_Hra` | |
| X | | | `U_Pushka` (cannon) |

Keys of the `[FIXED_PRODUCE]` lists of the 12 playable nations (number of entries): A 8,
B 8, C 7, D 14, E 30, F 31, G 4, H 11, I 7, J 11, K 12, L 7, M 4, N 27, O 7, P 9, Q 67,
R 19, S 7, T 26, U 8, W 30, Y 21. The game screen's own keys come first: U, I, M, Q, O and L
toggle their panels and views and never reach these icons.

## Editor (test field)

The main menu's "Editor" opens a blank grass field for two human players with the original
editor's placing window ("Einheit wählen", docs/ui.md "Editor: the placing window") at the
right, in the column of the side panels (`crates/acr-game/src/ingame/editor.rs`). Unlike the
original's editor it places many units at once and whole formations ready-formed; what it does to
the world is an editor input (`ingame/editor/input.rs`: units, buildings, Kampf, trees and stones,
terrain dabs), applied between two ticks and logged with its tick in the savegame (version 4), so a
saved editor game loads with everything the editor did, the painted ground included; it is not a
network game. The rules of the settings apply (`hit_locations`, `body_spacing`). F2 or a click on the
title folds the window; the wheel over it scrolls the icons.

| In the window | What it does |
|---|---|
| The eight colours | the owner of the placed units: players 1 to 7 and, the eighth, the neutral player (wild animals) |
| Nation combo box | lists the 12 playable nations, then Tiere, Kanonen, Natur and Gelaende (ACR's own lists); a click opens it, a line picks it; a right click opens the army menu ("Army presets" below) |
| Icon grid | the nation's units under Infanterie, Kavallerie and Artillerie, as `ICONS.GP` icons; a click picks the type at Basis (again: unpicks); while picked, a left click on the map places it. A right click opens the icon's training levels, see below. Marine (ships, only on deep water, as `sea_ground`) and Gebaeude follow, buildings put finished and free where their footprint is free; vegetation and terrain are not placed yet (#406) |
| Natur list | the map's sprite lists as frames of their pack (the name where the pack is missing), under Baeume (trees that are a wood source), Buesche (other trees), Steine (stones) and Vorkommen (stones that feed a mine, `[INTERNAL_SOURCE]`); a click picks the type, a left click on the map puts one object there. Not on deep water (`SEA2` depth above 128), not off the map. A rock locks its ground cells like a loaded one (`World::add_map_object`, docs/simulation.md "Passability") |
| Gelaende list | ACR's own terrain tools; the original editor's ToolBox/ToolOpt (loaded at 0x5ba450) are untraced. Under Werkzeug: Anheben, Absenken, Ebnen (pulls the ground to the height it had where the stroke began), Wasser (a pool, shallow at its rim and deep inside, where ships float and land units stop) and Land (dries it); under Boden fifteen ground textures (Gras 0, Wiese 1, Erde 71, Schlamm 29, Sand 72, Fels 8, Waldboden 28, Schnee 103, Feld 27, Rissig 42, Roterde 66, Kies 14, Wueste 120, Steppe 93, Pflaster 24, docs/ground.md) in the colour the minimap gives them. With a tool picked the left button paints: the press makes a dab and, held, the cursor strokes: a dab whenever it moved half a radius or 0.1 s passed (at most one per frame). A map with area tables (`TOP1`/`TOPW`) is refused: the editor's fields have none |
| Scroll bar | the arrows scroll a row, the track a page; no dragging |

Under the window ACR's own controls:

| Line | What it does |
|---|---|
| Pinsel | (Gelaende only) the brush radius in world pixels: 32, 64, 128 (the start), 256 or 512; the arrows step it |
| Anzahl | 1, 5, 10, 15, 36, 72, 120, 196, 392, 588, 784 or 980 |
| Formation | lose (a square block) or the formations the type's officers lead: Linie, Kolonne, Karree for infantry, the cavalry wedges as named in `ORD_GROUPS.LST` |
| Ausbau | the picked type's training level: `Ausbau n/m: name`, n of its m upgrades applied (set by the icons' right-click drop-down) |
| Richtung | the facing, in eight steps; kept per owner |
| Besitzer | the owner picked among the colours |
| Kampf | a click cycles AUS (every player is everybody's ally, nobody attacks), AN alle gegen alle (every player fights every other), Teams (owners with the same team number are allied). In Teams a right click on a colour's swatch cycles its team 1 to 4, shown as a small digit on the swatch (start: 1, 2, 3, 4, 1, 2, 3). The neutral player (animals) is hostile to everyone unless the mode is AUS. The rule sets the alliance masks (`NMask`) of the nations and objects, as the mission scripts do; the editor hands them to the script state every frame, since that copies them to the world each tick |
| Kanonen sofort laden | reloads every cannon on the field at once (its reload counter cleared) |
| Kanonen: sofort nachladen | AN: every cannon is reloaded before each tick, so it fires as soon as it is aimed (a test switch; starts AUS) |
| Ich steuere | which player's units the mouse selects and commands; a click goes to the next player (neutral included) that has living units |

Moving and sizing (ACR's own; the original's window is fixed; `ingame/editor/frame.rs`): the title row
holds a handle (two columns of dots, "Editor verschieben") and a "_" button ("Editor minimieren"); the
bottom-right corner holds a grip ("Editor Groesse"). Dragging the handle moves the window and the box of
controls under it; dragging the grip resizes it: one more icon column per 44 pixels of width over the
original's 249 (five at the original's size), more visible rows with the height, the scroll bar and the
clipper following, the controls box as wide as the window (longer lines). The size is never below the
original's and the window, with its controls box, never leaves the screen (so the height has room only
as far as the controls box under it fits). A drag works with the left button and with the right one: on
touch a plain drag from the handle or grip, or a long press on it and then a drag (touch.rs turns the
long press into the right button). "_", the title or F2 folds the window to its title row (the handle and
"_" stay on it) and unfolds it. Place, size and folded state are kept per session in `settings.txt` as
`editor_window=x,y,w,h,folded` (a UI setting: not a rule, not in the savegames; unset: the original's
place). `tests/e2e/editor_window_move.json` covers it.

The test driver lists the window's controls in `ui` as `editor/<n>` (names like `Anzahl +`,
`Ausbau Basis`, `Nation Frankreich`, `Spieler 2`, `Neutral`, an icon by its name and type id),
so `tests/e2e/editor_window.json` and `editor_levels.json` click them by label; `editor_players.json` and `editor_teams.json` cover the Kampf modes, `editor_world.json` and `editor_ships.json` the buildings and ships, `editor_nature.json` the Natur list and `editor_terrain.json` the Gelaende tools (read back with the driver's `ground`, docs/testing.md); `editor_save_load.json` and `editor_map_save.json` save an editor game and load it again: units at a training level, a formation, a building, a tree, painted water with a ship on it, a hill and a texture all return.

**Training levels.** A right click on a unit icon opens a drop-down (the combo box's list look)
under it: "Basis" (no upgrade), then one line per upgrade that changes how the type fights
(damage, protection, shield, life, range, reload pause, speed, cannon spread; not prices or
build times; `upgrade::of_type`) in the nation file's order. A line is the upgrade's text
as the game's upgrade hint shows it, cut before its parenthesised effect, and the effect as
the upgrade defines it: `Spezialmusketen kaufen  Nachladen -35%`; an upgrade without a text
shows the effect alone (`Schaden +10%`). Lines are cut to about 320 pixels ("..."). A choice picks the
type at that level: exactly the upgrades up to and including that line. Escape, a click
outside or a choice closes it; a right click on the map still stops placing (and, with the
drop-down open, closes it). The level is the picked type's: picking another icon with the left
click starts at Basis again. The test driver's `state` with `detail` lists each object's
`adv` (life, damage and pause per attack index of its owner's characteristics).

The levels apply the upgrades that change the type's characteristics (damage,
protection, life, range, cannon spread `RAZBROS`, reload pause, speed; `upgrade::of_type`,
in the nation file's order) as if researched, without marking them researched. Like researched
upgrades it holds per owner and type: placing a type at another level changes that owner's
units of the type already standing too, so compare levels between Spieler 1 and Spieler 2. A
formation's officer, drummer and flag bearer get the same level, as far as their own upgrades go.

A formation is placed standing on its slots with its officer, drummer and flag bearer, in the
smallest size that holds the count; above the largest size (196) several are placed side by
side across the facing. Right click stops placing; F2 or the title folds the panel; the
wheel over the panel scrolls the list. Fighting starts switched off.

### Army presets

A right click on the nation combo box opens a small menu under it (a button beside the box
would not fit in the 249 px window): Klein, Mittel, Gross, and above them the century for
the nations that have several (England, Spanien, Frankreich: 17., 18., early 19.; USA: 18.,
early 19.; the natives have one army). A size arms the preset; the next left click on the
map places the army for the chosen owner, centred on the click and facing the Richtung. The
status line shows the soldiers placed or why nothing was (an army that would leave the map,
320 px from its edge, or stand in water is not placed at all). A right click on the map, or
picking an icon, disarms it; the armed preset stays armed for more clicks like a picked
type. Not in the original. Upgrade levels are not touched; Tiere and Kanonen have no armies.
The test driver: `rclick` on `Nation`, then `click` on `Armee Mittel`, `Armee 17. Jahrhundert`
(`tests/e2e/editor_army.json`).

The code is `crates/acr-game/src/ingame/editor/presets.rs`: `place_preset(world, nation,
size, era, owner, at, facing)` places one (the nation is an index in the combo box's list,
`era` is `None` for the natives), `blocks(...)` lays it out as a list of bodies: unit type,
soldiers, formation shape, offset (forward, side) from the clicked point, facing relative to
the army. A preset is a doctrine (rows of bodies, front to back, per size) and a roster (the
nation's unit type for each role); the offsets are computed from the formation shapes' real
slot extents with a 64 px gap between bodies, so bodies never overlap whatever the types.
The unit tests (`cargo test -p acr-game presets -- --ignored`, with `ACR_GAME_DIR`) place every
nation, century and size at eight facings and check that every type exists, every formation
has the size asked for, nothing leaves the map and no two units overlap (0.9 of the sum of
their radii: the engine's diagonal facings draw formations about 6 % tighter).

**Sizes** (formation bodies, not counting skirmish screens, guns and militia): Klein 2
(about 80 to 115 men, 0 to 2 guns), Mittel 4 to 6 (about 315 to 510 men, 4 guns
for the Europeans), Gross 11 to 14 (about 980 to 1660 men, 6 to 8 guns for the Europeans). Formations come in the original's sizes (15, 36, 72,
120, 196 foot; 40, 90, 160 horse), and the presets use 36 to 120 foot and 40 or 90 horse.

| Family | Nations | Layout, front to back (Gross; Klein and Mittel take part of it) |
|---|---|---|
| European, 17th | England, Spanien, Frankreich | skirmishers and 3 batteries of 2 guns in front; first line: horse wing, shot (Linie 72), pike block (Kolonne 72), shot, shot, pike block, shot, horse wing; second line of 120: shot, pikes, shot; one horse body in reserve. Pikes: EngPik, SpnAlb (halberdiers), FrnPik |
| European, 18th | England, Spanien, Frankreich, USA | skirmishers (EngTap, FrnBuk, SpnS15) and 3 batteries of 2 guns in front; first line: horse wing, 2 lines of 120 Fuesiliere, a battery between, 2 lines, horse wing; second line of 3 lines (the USA with Miliz loose on both flanks); 2 horse bodies in reserve |
| European, early 19th | England, USA | skirmishers and 3 batteries in front; first line as the 18th (horse wing, 3 lines, a battery, 3 lines, horse wing); second line: Miliz (USA), Karree (72), line (120), Karree, Miliz; one horse body in reserve. Mittel has one Karree in the line, Klein one beside its line |
| European, early 19th | Spanien, Frankreich | grand battery (4 batteries of 2 guns) between two skirmish screens; one rank of 6 battalion columns (Kolonne 120) with a horse wing at each end; behind it 2 columns of 72 and 2 horse bodies |
| Woodland | Delawaren, Huronen, Irokesen | loose; a screen of 3 loose groups of shooters (72) in front, then 6 loose groups of 120 warriors (Lanzenkaempfer DelPik, Tomahawkwerfer IroTam), behind them 6 groups of 120 archers |
| Southwest | Pueblos | as Woodland, with their own arquebusiers as the front line and a captured-horse body (PueVsdA, loose) on each flank |
| Plains | Sioux | hunters (SiuLut, loose, 3 groups of 72) in front; a row of cavalry wedges (Keil 90): 2 on each wing (mounted shooters), 4 in the centre (lancers); 4 bodies of mounted archers (thin line) behind |
| Mesoamerica | Maya, Inka, Azteken | in front 4 loose groups of 36 (Inka: slingers; none for the Maya and Aztecs); the line: 4 bodies of 72 warriors, an elite body (Kolonne 120), 4 bodies of 72; behind it 4 bodies of 72 archers |

Totals per nation are printed by `cargo test -p acr-game print_the_presets -- --ignored
--nocapture`: for example England 18th Klein 114 (2 guns), Mittel 459 (4), Gross 1280 (8);
Azteken 108, 456, 984; Delawaren 108, 360, 1656; Sioux 80, 422, 1296.

**Unit types.** The game's unit lists carry three European generations: the 17th century
(Pikenier, Musketier, Dragoner 17. Jhd.), the 18th (Fuesilier, Dragoner 18. Jhd.) and nothing
of its own for the early 19th, which therefore reuses the 18th's types in another order of
battle (columns, squares, grand battery). The Europeans' only cavalry are the Dragoner
types, in the formation `PRUS` (a line) for the wings. The Spanish skirmishers are the
Hakenbuechsenschuetzen (SpnS15), the USA's are the Trapper (EngTap(US)); England's trappers
and France's Freibeuter are the other skirmishers. Natives without a melee type use what
they have: the Aztecs' Speerwerfer (AtcMet) form the front line, the Pueblos' arquebusiers
(PueS15) too; the Sioux have no foot soldiers but hunters, so their line is horse.

**Sources of the orders of battle** (from the literature, simplified to what the unit lists
can show; not checked against the books during this work, so treat the details as the
author's reading):

- 17th century, pike and shot: Rocroi 1643 (the Spanish tercios, pike blocks with shot at the
  corners, against Conde's French in two lines with cavalry on both wings) and Naseby 1645
  (the New Model Army: foot in the centre, shot on both sides of the pikes, horse
  on both wings, dragoons on the flank). Guns in front or between the foot. C. Duffy, *The
  Military Experience in the Age of Reason*; G. Parker, *The Army of Flanders and the Spanish
  Road*; R. Brzezinski, *The Army of Gustavus Adolphus*.
- 18th century, linear: Blenheim 1704 (Marlborough: infantry in two lines, cavalry on the
  wings and in the second line, guns in front of the centre, the villages held by foot), Fontenoy
  1745 (the French in a line along the ridge with guns and redoubts, skirmishers in the woods,
  horse in reserve behind) and Saratoga 1777 (Continentals and militia, Morgan's riflemen and
  light infantry on the flank, guns on the line). D. Chandler, *The Art of Warfare in the Age of
  Marlborough*; C. Duffy, *The Army of Maria Theresa*; R. Ketchum, *Saratoga*.
- Early 19th century: Waterloo 1815 (Wellington's foot in line behind a ridge with skirmishers
  in front, squares against horse, guns between the brigades; the French in battalion columns
  and a grand battery of about 80 guns), New Orleans 1815 (regulars and militia in a line, guns
  between, riflemen on the flanks), Bailen 1808 (Spanish in lines and columns). D. Chandler,
  *The Campaigns of Napoleon*; J. Haythornthwaite, *Waterloo Men*.
- Mesoamerica: Aztec armies fought in units of 400 and 8,000 men, opening with missile troops
  (archers, slingers, spear throwers) and closing with the warriors in the line; in the
  presets the missile troops stand behind the warriors, as the editor's brief asks. The Inka
  army was divided into units on a decimal pattern, with slingers and archers before the
  spearmen; the Maya fought in loose groups under chiefs with an elite guard. R. Hassig,
  *Aztec Warfare*; J. Rowe, "Inca culture at the time of the Spanish conquest"; D. Webster,
  "The Not So Peaceful Civilization" (Journal of World Prehistory 14, 2000).
- Woodland: the Iroquois and Huron fought in loose lines or crescents with the archers and, from
  the 17th century, musket men behind and between the warriors, in ambush and without
  formations; D. Richter, *The Ordeal of the Longhouse*; W. Starkey, *European and Native
  American Warfare 1675-1815*. Plains: Sioux war parties on horseback, in groups, charging
  in a front with the archers and shooters on the flanks, the foot hunters scouting; R. Hyde,
  *Red Cloud's Folk*. Pueblos: the revolt of 1680 with bows, captured Spanish arms and horses.


### Battle view (Schlacht)

The button in the window's title row (right of "Einheit waehlen"; a combo box line would
shift the nation indices the rest of the editor counts by) switches the window to a second
view and back ("Einheiten"). Not in the original. It offers, for Seite 1 (player 1) and Seite 2
(player 2), a nation (arrows, the 12 playable ones; England against Frankreich to start) and
a century where the nation has several, then the size (Klein, Mittel, Gross), a switch per side
("Seite 1: Spieler", "Seite 2: KI"), "Aufstellen" and the swords button.

"Aufstellen" places both armies (the army presets above) facing each other across the middle
of the map: Seite 1 facing east on the west half, Seite 2 facing west on the east half, each
centred across the line, the fronts 1.5 times the longest range of their main infantry apart
(a musket 1100 px, so 1650; at least 400). The map is square, so the line of battle runs west
to east and the widths (Gross: 4 to 8.7k px) lie across the north-south axis, which always
fits. An army that would leave the map or stand in water places nothing, for either side. The
camera centres between the armies. A second "Aufstellen" first removes the units the first
one placed (their ids stay used), so a battle can be re-rolled, and ends the fight below. It
only places: nothing moves or fights until the swords.

The swords button (the 41x41 icon `ATAKA2` of `ICONS.GP`, two sabres on grey; the name `Kampf`
without the icon list) starts the fight: the editor's Kampf is switched on (all against all,
unless it is on already) and the battle controller (`crates/acr-game/src/tactics/`) commands
the armies. Without placed armies the status line says "Erst aufstellen". A side's switch
decides how much of its army the controller commands: under **Spieler** (Seite 1 to start)
only the guns are automatic and the player commands the rest; under **KI** (Seite 2) the whole
army is the controller's. The switches also work while the fight runs, and KI against KI is
there to watch. The controller is not in the original, whose AI cannot drive editor armies
(only its role names and cadence are reused); it lives in `acr-game`, not in the simulation.

*The controller.* Pure and integer only: from the world and its own small state it produces
`Command`s, every 20 ticks per side (side 2 offset by 10, the original's brigade orders run on
the owner's city tick, 0x434486), and never changes the world. Its orders are not in the
savegame: it is built again from the logged editor inputs (`Battle`, `Fight`) and gives the same
orders on the replay, at the same point of the tick as live play (after the player's and the
mission's, before the step). Each army is a list of bodies with a duty (`Guns`, `Line`,
`Melee`, `Screen`, `Missile`, `Cavalry`, `Reserve`) from the roster's roles; the first
behaviour is the batteries:

- A gun is ordered `Attack` and, in the same batch, `StandGround`, only on a target inside
  `[r1, r2 - 64]` of its ranged attacks. `Attack` (priority 0xFE) on a target out of range
  makes a gun drive there and clears stand ground; a standing unit drops a target out of range
  (0x5204aa) and a blocked shot without walking. A gun gets no other order, so it never moves.
- The target is a body's man nearest the gun (lowest id among equals). Its score is the number
  of the body's men within 160 px of him, times 3/2 for a column or a square, 2 for the
  enfilade (the body's facing within 32 of a right angle to the bearing), 2 for cavalry that
  came 30 px nearer the guns since the last decision, 3 within 600 px of the gun, and halved
  for enemy guns. A target is refused when one of the side's own units stands 64 px to 700 px
  beyond the aim point along the line, within 48 px of it (a ball) or a quarter of the
  distance to either side (canister, closer than 1500 px).
- A target is kept until it is dead, out of range or blocked, or another scores more than 3/2
  as much. An order is issued only on a change (or when the gun lost its order).
- On the player's side, a gun that has an order other than the controller's attack, or has
  moved more than 32 px from where it was placed, is the player's from then on.

#### Battle tactics

Every constant below is a named `const` with a doc line in `crates/acr-game/src/tactics/`.
None of the numbers is the original's (its AI cannot drive editor armies); the engine
mechanics they rely on are, with the addresses followed: `ReformBrigade` 0x4e1cd3, stand
ground on a `#KARE` formation (`kare_face_outward` 0x4dfe94), `StandGround` 0x4e09c7 and the
target drop 0x5204aa, `GroupSend` 0x4ac776 (one formation per command), formation walking
0x41b83a (members walk to their own slots, the shape is not kept on the way), formation melee
`Bitva` 0x41ee89, the brigade orders on the owner's city tick 0x434486, the gun's choice of
ball or canister (`auto_canister` 0x526349, `artillery.rs`).

*Pictures.* Each decision reads, per body: the centroid and its place in the army's frame
(`f` ahead, `s` to the right, from integer tables), the men alive and at the start, its
formation and group, whether it is `in_order` (at least 80 % of the soldiers within 64 px of
their slot), mounted (usage 8, 22 or 24), the reach (the largest ranged radius, a body that
reaches 150 px or less fights in melee) and the men in panic. Distances are taken between
centroids in world pixels.

*Line and melee foot* (`line.rs`). The foot waits behind its guns (cannonade) until the enemy
front is within the reach + 600 px of the line or 600 ticks have passed. It advances in bounds
of 160 px (`MoveFacing`), the next one ordered only when every line body is in order (after 300
ticks it goes on without a straggler). A line halts at 9/10 of its reach from the nearest
enemy foot body (a column at 10/10; a halt is within 24 px) and stands ground, which makes it
fire on its own. After 400 ticks (column 200, pike and shot 300) it makes a second bound to
6/10 of its reach. It charges (`AttackMove` at the enemy body in front, ordered again when the
body moved 150 px) when that body has at most 60 % of its start, when it has 3/2 of the
enemy's men, or after 400 ticks at close range; one body's trigger sends the whole line. The
melee foot keeps 120 px behind the line's front and charges with it, or alone against an enemy
within 300 px (+ the 24 px slack).

*Squares* (`karree.rs`). A line that sees an enemy riders body (5 or more, cavalry or a wing)
within 350 px, or within 700 px having come nearer by 30 px since the last decision (plus the
distance it gained, at most 300 more, so that dragoons covering 200 px a decision are seen at
about 900 px), is `Reform`ed to the group `KARE` if its group lists it among the buttons, and
stands ground at a later decision, once the square is in order (a reform ends stand ground,
and standing ground on a square turns its men outward). After 3 decisions without riders
within 1100 px it reforms to the group it came from. Nothing changes while more than 30 % of
the body fights within 100 px. A line without the button and the melee foot stand ground and
`Face` the riders; mounted bodies never form squares. A body in a square is not ordered by the
line.

*Cavalry wings* (`cavalry.rs`). A wing holds until 200 ticks after the cannonade and rides
round the enemy's box on its own side: waypoint 1 at 300 px short of the nearest enemy man and
400 px outside the box's edge, waypoint 2 level with the middle of the box, both inside the
map margin of 320 px; with less than 150 px left outside the box it is blocked and goes for
the guns and skirmishers in front. A waypoint is reached when the wing's nearest man is within
200 px (a wing's formation is hundreds of pixels deep, its centroid trails). After 1500 ticks
it charges wherever it is. The charge goes to the best target: score by the kind of body
(unprotected guns 4, skirmishers 3, a line hit from 48/256 turns or more off its facing 3,
other bodies 1; riders always 1; pikes, squares and guns with foot within 250 px 0 or 1)
divided by the distance, kept unless another scores 3/2 as much. Types with `ARMATTACK` (the
dragoons `EngD18`, `FrnD18`: `USAGE STRELOK`, sabre 40-80 and carbine) get `MeleeOnly(on)`
for the charge. A wing with less than 60 % of the riders it charged with rides home
(`MeleeOnly` off, `Reform`), rests 200 ticks and goes again; below 30 % of its start it is
spent and the reserve takes its place. A resting or waiting wing with at least 50 % of its
start intercepts enemy riders that came 30 px nearer the own foot or guns and are within
1000 px, until they are 1500 px off.

*Skirmishers* (`screen.rs`) fire in front of the line on their own. They fall back once, to
250 px behind the line's front and 150 px outside its nearer flank, when formed enemy foot is
within 500 px, riders within 900, or the own line within 200; there they stand ground.

*Reserve* (`reserve.rs`) follows 350 px behind the line's front. A first-line body with less
than 40 % of its start, no formation, or 30 % in panic is broken: the nearest reserve body
of the same arm takes its duty, the broken one re-forms and becomes the reserve.

*Native doctrines* (`native.rs`). Warband: the warriors rush (`AttackMove`) an enemy within
700 px, the archers (`Missile`) follow 150 px behind the warriors' front and halt at 9/10 of
their bow range, standing ground to shoot. Clans: the warriors rush from 900 px, and the
outermost warrior group on each side (with at least 3 groups) rides round the flank like a
wing, 600 px outside the box. Riders: the lancer wedges hold until the mounted archers have
shot for 200 ticks from their halt, then charge from wherever they stand; the wings flank.

*Guns* (`guns.rs`): see above. *Driver:* `state.battle.sides[0..1]` has `phase`, `alive`,
`guns_drift_max`, `gun_orders`, `halts`, `karrees`, `charges`, `rallies` and `reserves` while
the controller runs. `tests/e2e/editor_battle_tactics.json` plays England against Frankreich
(Mittel, both KI) for 2500 ticks on the real data. The code is
`crates/acr-game/src/ingame/editor/battle.rs` (`origins`, `gap_of`, `deploy`, `armies`).
The driver lists `Schlacht`, `Seite 1 Nation -`/`+`, `Seite 1 Jahrhundert -`/`+`, `Groesse -`/`+`,
`Seite 1 Steuerung`, `Seite 2 Steuerung`, `Aufstellen` and `Kampf`.
