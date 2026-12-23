# Design

## Why it exists

Every game port needs the same platform: options with defaults, a file that remembers the
player's choices, a menu, command-line flags, and decisions about where files go. Each port
so far rebuilt it, made different choices, and repeated the same small mistakes. This
library is that platform done once.

**The standard is an established port's.** One port already ships this design to real
players (a JSON config in two layers, portable paths with environment overrides, an option
registry). The library reproduces its behaviour exactly: the same file names and structure,
the same merge, the same messages. So that port adopts it with no change its players can
see. Ports still in development adopt it and change whatever is needed.

## Paths (`paths`)

| Kind | Variable | Default (under the game folder) |
|---|---|---|
| config files | `<PREFIX>_CONFIG_DIR` | `.` |
| saves | `<PREFIX>_SAVES_DIR` | `saves` |
| original game data | `<PREFIX>_GAMEDATA` | `gamedata` |
| baked (generated) data | `<PREFIX>_BAKED_DIR` | `baked` |

- **The library decides where things live, not what they contain.** Every game needs the
  same answers about where its config, saves and data go, portable or not. Deciding that
  once spares each new title the work. What goes in those folders (save formats, data
  layout) stays with the game.
- **Portable by default:** one folder is the whole game, movable to another machine as it
  is. Retail packaging is expected to be flat: the binaries, with the data beside them.
- **Finding the game folder:**
  1. `<PREFIX>_ROOT`, when set, is the game folder: a launcher that lives elsewhere can
     force it.
  2. Otherwise, the working directory, if it already looks like the game's folder: it holds
     the game data folder, the baked folder or the player's config file. A development run
     from a source checkout and a launcher that sets the working directory both land here.
  3. Otherwise, the executable's own folder: in a flat package, a double-click from a file
     manager (which often starts in the home folder) still finds the game.
  This is the rule an established port's launcher already applies before it starts the
  game. Applied inside the game, the binary works the same with or without a launcher.
- **The game sets its layout:** the variable prefix, the config file name and each kind's
  default folder. An established game keeps its folder names, so existing installations and
  their saves keep working.
- **Used as given:** a variable's value is a path, absolute or relative to the working
  directory; nothing is expanded (no `$VAR`, no `~`). Unset or empty means the default.
- **XDG is the packager's choice,** set per kind in a wrapper or a Flatpak/Snap manifest.
  The library resolves no platform directories: there is no single agreed XDG layout for a
  game, and a one-switch mode would just be one interpretation of it.
- **Open: new kinds.** Later games may need locations the first ones did not (shipped
  extras beside the executable, screenshots, logs). Adding each to a fixed list for every
  game would pile up cruft. Not solved yet; the likely answer is kinds a game declares
  itself, with the four above as the common ones.

## The config file (`layered`)

- **JSON only,** for now: the established port uses it, and the port in development moves
  to it. Another format could come later behind the same layers; nothing needs it yet.

- **`<name>.json.defaults`:** generated from the game's `Config::default()`: every option
  with its default, plus `_readme` (what the file is) and `_version` (the schema stamp).
  Written when missing, rewritten when the stamp differs from the game's. It is the
  always-current reference of every option; it is not for editing.
- **`<name>.json`:** the player's, optional and sparse, same structure. The menu writes into
  it one option at a time (`persist`), touching only that key, so hand edits and keys this
  version doesn't know survive. Deleting a key returns the option to its default (`unset`
  does the same).
- **Loading:** the player's file is deep-merged over the baseline (objects key by key, other
  values replaced) and deserialized with `#[serde(default)]` structs. Unknown keys are
  ignored, so older and newer binaries can share a file. Malformed JSON is an error, never a
  silent fallback to defaults. A file the player named (`--config`) must exist.
- **Absent or set:** never touched means absent, and the option follows the code's default
  in every later version. Chosen means present, even when the value equals today's default.
  Never write the whole config to the player's file: that freezes every default of the day
  into it and makes later default changes invisible to that player.
- **The version stamp** must be bumped whenever an option is added, renamed, retyped or its
  default changes, or a stale baseline is merged under the player's file. A test in the
  game should compare a committed baseline with `Config::default()`.
- **Writes are atomic:** a temporary file beside the target, then a rename.

## The option registry (`registry`)

One declarative table, one row (`Spec`) per option, which every other surface is a view of:
the menu, the command line, the generated help and the fidelity rollup. Adding an option
means adding a row.

- **path:** the option's dotted path in the config (`render.enhancement.smooth_shading`).
- **domain and group:** where the menu lists it (a tab, and a heading within it).
- **label and help:** the menu text and the hover explanation; each choice has its own.
- **class:** how it relates to the original game: `Preference` (neutral: volume, bindings),
  `Enhancement` (fair improvement), `Debug` (lets you see more, changes nothing), `Patch`
  (fixes an original bug, with the original behaviour as the other arm), `Cheat` (power the
  original never gave, or a changed simulation parameter).
- **faithful:** the original game's value. The rollup counts the options holding anything
  else: a run is `Faithful`, `Enhanced` (enhancements or debug views on) or `Modified` (a
  cheat on); patches are counted apart and never change the verdict. An optional override
  is faithful when unset (null), so any value in it counts.
- **advanced:** whole groups hidden from the menu, and their hotkeys dead, until the menu's
  advanced switch is on (debug, patches, cheats, simulation parameters); the file and the
  command line reach them always.
- **widget:** read-only, toggle (over any two values, so an enum with two arms works too),
  choice, slider (min, max, step), stops (fixed values with names), or presets.
- **presets:** a row with no option of its own that sets several options at once. Which
  preset is current is never stored but read back from the options (the first preset they
  all match, else "custom"), so there is nothing extra to persist or to fall out of step.
  A menu change to it writes its options, not itself.
- **show:** an optional function for how the value reads (`"off (no fog)"`, `"20 tiles"`)
  when the widget's labels aren't enough.
- **CLI flag and hotkey,** optional.
- **mutability:** `Live` (applies at once) or `Startup` (read at start or level load; the
  menu shows it greyed).
- **persists:** whether menu changes are written (a situational control the game resets
  itself, such as game speed, isn't).

**Data, not code.** A row lists its values as literals and the library reads and writes the
option through the serialized config, so a game writes no getter or setter per option, and
the table can be a `const`. The game keeps its typed `Config` for everything else. Values
compare as numbers within a small tolerance, because an `f32` through JSON isn't exact.

**Checked against the config.** `Registry::check`, called from one test in the game,
proves the table: every path exists; every listed value (the original's, each selection, a
slider's ends, each preset's) can be written and reads back as itself, which catches a
serde rename or legacy alias drifting from the table; every toggle's and choice's default is
one of its selections; each preset reads back as itself; and every option in the config is
in the table or under a path the game names internal (key maps, a data location, the
menu's own state). An option can't be added to the config and forgotten in the menu.

Game-specific concerns stay in the game: what an option does, and any session rule (a
network game pinning options to the host's values, an option shown only while a gamepad is
connected).

## The command line (`cli`)

- **Overrides for one run.** Every option can be set with `--set path=value`; an option
  with its own flag (a `--sky`/`--no-sky` pair for a toggle, or `--fog-distance TILES`) by
  that flag, also as `--flag=value`. Toggles take `on`/`off`, choices, stops and presets
  their labels; other values are read as JSON, else as a string, so an enum's serde name
  or legacy alias works. All in any case: labels directly (`check` refuses labels of one
  row that differ only by case), anything else by a retry in lower case when the text as
  typed fails, so a string option such as a path keeps its case. The typed config has the
  last word: a value its type can't take is an error naming the flag, never a silent
  default.
- **Never persisted.** Overrides change the loaded config only. The player's file receives
  just the one option a menu change persists, so a flag can't leak into it.
- **The game's own loop.** The game keeps parsing its own arguments; it offers each to
  `Overrides::take`, which claims option flags and `--set`, and applies them after loading
  the config. Later flags win. Combinations (a "developer mode" flag that turns on several
  options) stay game code, applied before the overrides so single flags still win.
- **Value ranges** beyond a slider's are the game's to enforce, as for values from the file.
- **Help.** Laid out by the game in sections. An entry is its own flag with its text, or an
  option of the table, whose flags and text come from its row (choices listed from their
  labels: `--anti-aliasing off|msaa|1.5x|2x`), so the help and the menu can't drift.
  The standard `--set` entry takes its example from the game's own table (its first toggle
  outside the advanced groups), so the example is always a real path of that game.
  80 columns, flags from column 2, text from column 28, long flags on their own row.
  `check_help`, from a test in the game, proves every option flag is listed once, every
  listed option has a flag and a text, and every line fits.
- **Summary.** Every option under its group: a `•` where it differs from the original, the
  current value, its choices with the original's marked `*`, and how to reach it (hotkey,
  flags, path); options read only at start are marked.

## Bindings (`bindings`)

- **Actions** are one table: id (the key in the file), label, group, help, whether held or
  pressed, and how it meets modifiers it wasn't bound with.
- **Devices** each have a layout: the config path of their map, the slots per action, the
  modifier names, the shipped bindings, and the fixed actions. The map is a field of the
  config (`Bindings<Keys>`), read and written as `{ "<action id>": ["<binding>", …] }`.
- **Inputs are names** the game defines (`KeyW`, `Mouse:Left`, `View+North`): the layout
  says which exist, how they read in the menu, and which modifier a modifier key's own
  press carries. The library never sees a key code, so any windowing or input library
  works.
- **One owner per binding:** assigning a binding takes it off whichever action had it, and
  says which (for a notice). A slot's old binding is replaced; bindings stay packed to the
  front, because the file spells them as a list.
- **Fixed actions** keep their shipped bindings: not listed, not saved, and their bindings
  can't be given to another action.
- **Resolving a press:** the action bound to exactly that input and modifier set first;
  else a tolerant action bound to the bare input. So flying works with Shift held, and a
  bare-letter toggle can't shadow a Shift chord.
- **Absent or set, again:** a rebind persists that one action's key
  (`controls.keymap.throttle_forward`); resetting unsets the whole map. Reading is lenient:
  unknown actions and unreadable or fixed bindings are skipped with a note, and actions the
  file doesn't name keep their defaults. So does an action whose list named bindings of
  which none can be used: a mistake in the file, not a wish to unbind (that is `[]`).
- **A tap and a hold on one button:** `press_on` gives the press action bound bare to an
  input, for a button whose hold is taken by another action (a gamepad's layer button that
  also opens the map).

## The menu model (`menu`)

The menu's logic without its drawing. Each game draws its own way; everything it shows
and every change comes from here.

- **Tabs** are domains of the table, in the game's order and with its titles.
- **Rows** of a tab: a heading per group (the group's last part, uppercased, left out where
  it only repeats the tab's title), the group's options, and optionally the binding section
  after a chosen group (a heading per action group, a row per listed action, a reset row).
  Advanced groups are left out while the advanced switch is off; the game can hide rows of
  its own (an option that only means something with a gamepad connected).
- **Live:** a row can change now unless it is read-only, a startup option while the game is
  being played, or pinned by a session rule (a network game's host settings; a presets row
  is pinned when any of its options is).
- **Changed:** a value off the code's default, drawn bright; one at the default, quiet.
- **Help:** the option's text, and the current choice's (toggle, choice, preset, "custom").
- **The original's choice:** which selection is the original game's, so a menu can mark it
  its own way (`OFF (RETAIL)`); the summary's `*` uses the same lookup. A row's labels are
  in selection order (a toggle's: `off`, `on`), so label and mark line up. Toggles keep
  the words `on` and `off`, also the command-line words; how they are drawn (capitals,
  marks) is the game's.
- **Gamepad navigation:** the focus walks the tab bar, the live rows and the advanced
  switch; left and right step a value, press flips or steps, starts a capture on an action
  row, or resets the bindings; back goes up a level and finally closes. Each step reports
  what the game must do: apply and persist a change, capture an input, reset, flip the
  advanced switch, close.
- **Pointer:** a click on a toggle or choice steps it; a drag along a slider sets the nearest
  step or stop from the position. Hit-testing and scrolling stay with the game, which owns
  the geometry.

