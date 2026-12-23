//! CommonGameSettings: the settings platform a game port builds on, so adding an option is a
//! line of code and nothing about files, defaults or locations needs re-deciding.
//!
//! - [`paths`]: where the game's files live. One portable folder by default (config, saves,
//!   original data, baked data): `<PREFIX>_ROOT`, else a working directory that looks like
//!   the game's, else the executable's folder. Each game sets its folder names; per-kind
//!   environment variables move any of them (an XDG layout is a packager's wrapper, not the
//!   game's job).
//! - [`layered`]: the config file in two layers. `<name>.json.defaults`, generated, every
//!   option with its default, rebuilt when its `_version` stamp is stale; under
//!   `<name>.json`, sparse, holding only what the player set. An option the player never
//!   touched is absent and follows the code's default as it changes between versions; one
//!   the player set stays set, even to a value equal to today's default.
//! - [`registry`]: one declarative table of options (path, class, group, help, widget, CLI
//!   flag, hotkey, live or startup), read and written through the config by path, that the
//!   menu, the command line, the generated help and the fidelity rollup are views of; and a
//!   check that proves the table against the game's config.
//! - [`cli`]: options set for one run (`--set path=value` and each option's own flag, never
//!   written to the file), the generated `--help` laid out in the game's sections, and the
//!   options summary.
//! - [`bindings`]: the game's actions and, per input device, a map from action to bindings,
//!   kept in the config as an option subtree; inputs are names the game defines, so any
//!   input library works.
//! - [`menu`]: what an options menu lists, shows and changes (tabs, rows, live and changed
//!   state, help, gamepad navigation, slider drags), without drawing.
//!
//! The behaviour is the one an established port already ships (docs/design.md), so that port
//! adopts the library with no change its players can see.

pub mod bindings;
pub mod cli;
pub mod layered;
pub mod menu;
pub mod paths;
pub mod registry;
