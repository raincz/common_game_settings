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

## The option registry (planned)

One declarative table, one entry per option, which every other surface is a view of:

- **path:** the option's dotted path in the config (`render.enhancement.smooth_shading`).
- **domain and group:** where the menu lists it (`render`, `controls`, `audio`, `gameplay`;
  a group heading within).
- **label and help:** the menu text and the hover explanation, per choice where it has
  choices.
- **class:** how it relates to the original game: `Preference` (neutral: volume, bindings),
  `Enhancement` (fair improvement), `Debug` (lets you see more, changes nothing), `Patch`
  (fixes an original bug, with the original behaviour as the other arm), `Cheat` (power the
  original never gave).
- **fidelity rollup:** a run is `Faithful`, `Enhanced` (enhancements or debug views on) or
  `Modified` (a cheat or a simulation parameter changed); patches don't change the verdict.
- **advanced:** whole groups hidden from the menu until its advanced switch is on (debug,
  patches, cheats, simulation parameters); the file and the command line reach them always.
- **widget:** read-only, toggle, choice, slider (min, max, step), or stops (fixed values with
  names).
- **CLI flag and hotkey,** optional.
- **mutability:** `Live` (applies at once) or `Startup` (read at start or level load; the
  menu shows it greyed).
- **persists:** whether menu changes are written (a situational control the game resets
  itself, such as game speed, isn't).

Game-specific concerns stay in the game: what an option does, and any session rule (a
network game pinning options to the host's values).
