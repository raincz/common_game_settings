# CommonGameSettings

The settings platform a game port builds on, in Rust: where the game's files live, the
player's config file, and a declarative table of options that the menu, the
command line and the generated help are all views of. Adding an option should be a line of
code, with nothing about files, defaults or locations to re-decide.

## Status

| Part | State |
|---|---|
| `paths`: portable game folder (forced, working directory or beside the executable), per-game layout, per-kind environment variables | done |
| `layered`: sparse player file over a generated defaults baseline | done |
| `registry`: one const table of options (classes, groups, help, widgets, presets, CLI flags, hotkeys, live/startup), the fidelity rollup, a check against the config | done |
| `cli`: `--set path=value` and per-option flags for one run, generated `--help`, options summary | done |
| `bindings`: actions and per-device binding maps (keyboard, gamepad) as config options | done |
| `menu`: tabs, rows, live and changed state, help, gamepad navigation, slider drags | done |

## The two rules it exists for

1. **Absent or set.** An option the player never touched is absent from their file and
   follows the code's default as it changes from version to version. One the player set is
   kept, even when it equals today's default. So the player's file stays small, and the many
   advanced and debugging options a game carries never show up in it unless someone set
   them.
2. **One folder.** By default the whole game (config, saves, original data, generated data)
   lives in one folder that can be moved to another machine as it is. Environment variables
   move any part elsewhere, for packagers who want an XDG layout.

## Use

```rust
use common_game_settings::{layered::ConfigFile, paths::{Kind, Paths}};

// The standard layout; `.with_dir(Kind::Baked, "assets/baked")` and so on to change it.
const PATHS: Paths = Paths::new("MYGAME", "mygame.json");

let file = ConfigFile {
    path: PATHS.config_file(),
    version: 1, // bump when an option is added, renamed, retyped or its default changes
    readme: "The defaults, generated. Put your overrides in mygame.json.".into(),
    app: "mygame".into(),
};
let mut cfg: Config = file.load(false)?; // Config: Serialize + Deserialize + Default
cfg.render.smooth = true;
file.persist(&cfg, "render.smooth")?; // writes only that key
let saves = PATHS.dir(Kind::Saves);

// The option table: rows of literals, proved against Config by one test in the game.
use common_game_settings::registry::{snapshot, Lit, Registry, Spec, Widget};
const SPECS: &[Spec] = &[Spec {
    path: "render.smooth",
    domain: "render",
    group: "render · preference",
    label: "smooth",
    widget: Widget::toggle(["Pixelated", "Smoothed"]),
    faithful: Lit::Bool(false),
    ..Spec::NEW
}];
const REGISTRY: Registry = Registry { specs: SPECS, advanced: &[] };
assert_eq!(REGISTRY.check::<Config>(&["gamedata"]), Ok(())); // in a test
let verdict = REGISTRY.rollup(&snapshot(&cfg)).verdict;

// The command line: the game's own loop offers each argument to the overrides.
let mut overrides = common_game_settings::cli::Overrides::default();
let mut it = std::env::args().skip(1);
while let Some(arg) = it.next() {
    if !overrides.take(&REGISTRY, &arg, &mut it)? {
        // the game's own flags
    }
}
overrides.apply(&REGISTRY, &mut cfg)?; // for this run only, never persisted
```

## Docs

- [docs/design.md](docs/design.md): the standard it follows, file by file, and why.
- [docs/roadmap.md](docs/roadmap.md): milestones, adoption, open decisions.

## Development

`cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` are what
CI runs on every push (Linux, Windows, macOS), plus the tests on the oldest supported
toolchain (`rust-version` in `Cargo.toml`, the oldest game's). The toolchain is pinned in
`rust-toolchain.toml` so local and CI lint alike; there are no releases.

## Licence

GPL-3.0-or-later (see [LICENSE](LICENSE)). Not published to crates.io; depend on it by git.
