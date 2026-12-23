# Roadmap

## M1: paths and the two-layer file (done 2026-12-23)
- `paths::Paths`: the four kinds, `<PREFIX>_*` variables, values used as given.
- `layered::ConfigFile`: generated baseline with `_version`/`_readme`, sparse player file,
  deep merge, `persist` one key, `unset`, atomic writes. Tests pin the contract (absent
  options follow new defaults, set ones stay, unknown keys survive, malformed is an error).

## M1b: the game folder and per-game layout (done 2026-12-23)
- `<PREFIX>_ROOT`, else a working directory that looks like the game's folder, else the
  executable's folder; default folders resolve under it.
- Each game sets its kinds' default folders; the established port passes its own.
- A test for each of the three ways the game folder is found.

## M2: the option registry (done 2026-12-23)
- `Spec` with path, domain, group, label, help, class, widget, CLI flag, hotkey, mutability,
  persists; the advanced groups; the fidelity rollup over a resolved config.
- Read and write through the config by path (serde values), so a game needn't hand-write a
  getter and setter per option; typed access stays possible where a game wants it.
- A test helper: every registry path exists in `Config::default()`, every option of the
  config is in the registry or marked internal.
- Built as a const table of literals (no closures per option), presets as data read back
  from their options, and a check that also round-trips every listed value through the
  typed config.

## M3: the command line
- `--set path=value` for any option, plus the registry's named flags; a generated `--help`
  listing them by group, wrapped to 80 columns, advanced ones marked.
- Overrides apply for one run and are never persisted.

## M4: the menu model
- What a menu needs to draw and drive the options, without drawing: tabs, groups, rows,
  current value, choices or slider range, help text, greyed (startup) and hidden (advanced)
  state, the action for a change (set, persist). Each game draws it its own way.
- Key bindings as an option type (one or two keys per action), and gamepad bindings.

## Adoption
- **The established port** adopts everything in one step once the library is complete: the
  same file names, structure, merge and messages, so its players see no change. Its table
  becomes literal rows; its key and gamepad maps and the menu's own state are internal
  until the menu model (M4) covers bindings.
- **A port in development:** replaces its own settings and paths (currently a dense TOML
  file in the platform config directory, every option written on save; saves in the
  platform data directory) with the two-layer JSON and the portable layout. It takes
  whatever the library does; its owner migrates it, with no compatibility needed.

## Open
- Licence (both source ports are GPL-3; the owner chooses), public repository, crates.io
  once the API has settled (after M3).
- Whether the baseline keeps being merged from the file (today's behaviour) or from
  `Config::default()` directly with the file as reference only. The outcome is the same
  while the stamp is maintained; the file route also lets a packager ship different
  defaults. Keep today's behaviour unless there is a reason.
