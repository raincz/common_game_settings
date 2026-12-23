//! The option registry: one declarative table, one [`Spec`] per option, which the menu, the
//! command line, the generated help and the fidelity rollup are all views of. Adding an
//! option means adding a row.
//!
//! **Data, not code.** A row names its option by its dotted path in the config
//! (`render.enhancement.smooth_shading`) and lists its values as literals ([`Lit`]). The
//! library reads and writes the option through the serialized config (a [`serde_json::Value`]),
//! so a game writes no getter or setter per option. The game keeps its typed `Config` for
//! everything else: [`snapshot`] gives the value tree to read, [`edit`] changes it and turns
//! it back into the typed config.
//!
//! **Checked.** [`Registry::check`], run from one test in the game, proves the table
//! against the game's `Config`: every path exists, every listed value can be written and
//! reads back as itself (so a serde rename or alias can't drift from the table), every
//! default is one of its option's choices, and every option in the config is in the table
//! or named internal.
//!
//! Two axes describe each option:
//! - **where it lists:** its domain (the menu tab) and group (a heading within the tab);
//!   whole groups can be advanced, hidden from the menu until its advanced switch is on.
//! - **its class** ([`Class`]): how it relates to the original game. The rollup over a
//!   resolved config ([`Registry::rollup`]) turns the classes of the options that differ from
//!   the original ([`Spec::faithful`]) into one verdict for the run ([`Fidelity`]).
//!
//! What an option does, and any session rule (a network game pinning options to the host's
//! values, an option offered only while a gamepad is connected) stays in the game.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// How an option relates to the original game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Neutral, no bearing on fidelity: volumes, bindings, mouse axes, display settings.
    Preference,
    /// A fair improvement, without power the original never gave.
    Enhancement,
    /// Lets you see more (an overlay of the real simulation) and changes nothing.
    Debug,
    /// Power the original never gave (invulnerability, all spells), or a changed simulation
    /// parameter.
    Cheat,
    /// A fix for a bug of the original, with the original behaviour kept as the other arm.
    /// Counted apart: a patched run is still the intended experience, so patches never
    /// change the verdict.
    Patch,
}

/// The verdict for a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fidelity {
    /// Everything as the original (preferences and patches aside).
    Faithful,
    /// Enhancements or debug views on, no cheats.
    Enhanced,
    /// A cheat or a simulation parameter changed: not a faithful run.
    Modified,
}

/// Whether an option can change during play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mutability {
    /// Applies at once.
    Live,
    /// Read at start or at level load; the menu shows it greyed during play.
    Startup,
}

/// A value as written in the table: what the option holds in the serialized config. Integers
/// and floats are distinct because the config's types are (a whole-number field can't take
/// `20.0`). An enum option holds the name its serde form writes (`"retail"`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lit {
    /// No value: an optional override left to the game's own default.
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(&'static str),
}

impl Lit {
    /// The value as JSON.
    pub fn to_value(self) -> Value {
        match self {
            Lit::Null => Value::Null,
            Lit::Bool(b) => Value::Bool(b),
            Lit::Int(i) => Value::from(i),
            Lit::Float(f) => Value::from(f),
            Lit::Str(s) => Value::from(s),
        }
    }

    /// Does `v` hold this value? Numbers compare within a slider step's rounding.
    pub fn matches(self, v: &Value) -> bool {
        same(&self.to_value(), v)
    }
}

/// One choice of a [`Widget::Choice`]: the value it writes, its menu label, its hover text.
#[derive(Debug, Clone, Copy)]
pub struct Choice {
    pub value: Lit,
    pub label: &'static str,
    pub help: &'static str,
}

/// One stop of a [`Widget::Stops`] slider: a value and its name.
#[derive(Debug, Clone, Copy)]
pub struct Stop {
    pub value: Lit,
    pub label: &'static str,
}

/// One preset of a [`Widget::Presets`] row: a named set of values for several options.
/// Choosing it writes them all; which preset is current is never stored, but read back from
/// the options (the first preset they all match, else "custom"). So there is nothing extra to
/// persist and nothing to fall out of step.
#[derive(Debug, Clone, Copy)]
pub struct Preset {
    pub label: &'static str,
    pub help: &'static str,
    /// The (path, value) pairs it writes.
    pub values: &'static [(&'static str, Lit)],
}

impl Preset {
    /// Do all of its options hold its values in `cfg`?
    pub fn matches(&self, cfg: &Value) -> bool {
        self.values
            .iter()
            .all(|(path, lit)| get(cfg, path).is_some_and(|v| lit.matches(v)))
    }
}

/// How the menu shows and changes an option.
#[derive(Debug, Clone, Copy)]
pub enum Widget {
    /// Not changed from the menu (the command line and the file reach it).
    ReadOnly,
    /// An on/off switch over two values, `[off, on]` ([`Widget::BOOL`] for a plain bool;
    /// an enum with two arms works too). `help` is the hover text for each.
    Toggle {
        values: [Lit; 2],
        help: [&'static str; 2],
    },
    /// A choice among values (an enum's arms, usually).
    Choice(&'static [Choice]),
    /// A number from `min` to `max` in steps of `step`. Writes a whole number if the option
    /// holds one.
    Slider { min: f64, max: f64, step: f64 },
    /// A slider with fixed, named stops; a value between stops reads as the nearest.
    Stops(&'static [Stop]),
    /// A row with no config option of its own: it sets other options together. Its
    /// [`Spec::path`] is a name for the row only. `custom` is the hover text for the
    /// read-back state that matches no preset.
    Presets {
        presets: &'static [Preset],
        custom: &'static str,
    },
}

impl Widget {
    /// The values of a plain bool toggle.
    pub const BOOL: [Lit; 2] = [Lit::Bool(false), Lit::Bool(true)];

    /// A plain bool toggle with hover texts `[off, on]`.
    pub const fn toggle(help: [&'static str; 2]) -> Widget {
        Widget::Toggle {
            values: Widget::BOOL,
            help,
        }
    }
}

/// An option's own command-line flag; any option can also be set with `--set path=value`
/// ([`crate::cli`]). Flags set an option for one run and are never written to the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cli {
    None,
    /// A pair of flags for a toggle: `on` (`--sky`) and `off` (`--no-sky`, or another word:
    /// `--windowed`).
    Switch {
        on: &'static str,
        off: &'static str,
    },
    /// A flag taking a value (`--fog-distance 30`, or `--fog-distance=30`). `meta` names the
    /// value in the help (`TILES`); left empty for a toggle, choice or presets row, the help
    /// lists the labels instead (`off|msaa|1.5x|2x`). The value is read as by
    /// [`Spec::set_text`].
    Value {
        flag: &'static str,
        meta: &'static str,
    },
}

/// One option: where it is in the config, where it lists, what it means, how it changes.
/// Write rows with struct update syntax over [`Spec::NEW`], giving only what differs:
///
/// ```
/// use common_game_settings::registry::{Cli, Lit, Spec, Widget};
/// const SKY: Spec = Spec {
///     path: "render.sky",
///     domain: "render",
///     group: "render · preference",
///     label: "sky",
///     help: "Draws the cloudy sky.",
///     widget: Widget::toggle(["A plain sky colour", "The cloudy sky"]),
///     faithful: Lit::Bool(true),
///     key: Some("F6"),
///     cli: Cli::Switch { on: "--sky", off: "--no-sky" },
///     ..Spec::NEW
/// };
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Spec {
    /// The option's dotted path in the config, and its name on the command line
    /// (`--set path=value`). For a [`Widget::Presets`] row, a name for the row only.
    pub path: &'static str,
    /// The menu tab it lists under (the game names and orders the tabs).
    pub domain: &'static str,
    /// The heading it lists under; a whole group can be advanced ([`Registry::advanced`]).
    pub group: &'static str,
    /// Its name in the menu and the help.
    pub label: &'static str,
    /// The hover explanation of the option as a whole (each choice has its own).
    pub help: &'static str,
    pub class: Class,
    pub widget: Widget,
    /// The original game's value: an option holding anything else counts in the rollup.
    /// For a [`Widget::Presets`] row, the label of the original's preset.
    pub faithful: Lit,
    /// How the current value reads, when the widget's labels aren't enough
    /// (`"off (no fog)"`, `"20 tiles"`). Given the option's value.
    pub show: Option<fn(&Value) -> String>,
    /// The command-line flag that sets it for one run, if any.
    pub cli: Cli,
    /// The hotkey that changes it during play, if any (`"F6"`).
    pub key: Option<&'static str>,
    pub mutability: Mutability,
    /// Whether a change from the menu is written to the player's file. A situational control
    /// the game resets itself (game speed, reset at each level) isn't.
    pub persists: bool,
}

impl Spec {
    /// The base for a row: a live, persisted, read-only preference with nothing else set.
    pub const NEW: Spec = Spec {
        path: "",
        domain: "",
        group: "",
        label: "",
        help: "",
        class: Class::Preference,
        widget: Widget::ReadOnly,
        faithful: Lit::Null,
        show: None,
        cli: Cli::None,
        key: None,
        mutability: Mutability::Live,
        persists: true,
    };

    /// A row that sets other options ([`Widget::Presets`]) rather than holding one.
    pub fn is_virtual(&self) -> bool {
        matches!(self.widget, Widget::Presets { .. })
    }

    /// The option's value in `cfg` (None for a presets row or a path `cfg` lacks).
    pub fn value<'v>(&self, cfg: &'v Value) -> Option<&'v Value> {
        if self.is_virtual() {
            None
        } else {
            get(cfg, self.path)
        }
    }

    /// The current selection, for the widgets that have selections: a toggle's 0 (off) or 1
    /// (on), a choice's or stop's index (stops: the nearest), a presets row's preset, or the
    /// number of presets for "custom". None for sliders, read-only options and a value that
    /// is none of the choices.
    pub fn index(&self, cfg: &Value) -> Option<usize> {
        match self.widget {
            Widget::Toggle { values, .. } => {
                let v = self.value(cfg)?;
                values.iter().position(|l| l.matches(v))
            }
            Widget::Choice(choices) => {
                let v = self.value(cfg)?;
                choices.iter().position(|c| c.value.matches(v))
            }
            Widget::Stops(stops) => {
                let x = self.value(cfg)?.as_f64()?;
                stops
                    .iter()
                    .enumerate()
                    .filter_map(|(i, s)| Some((i, (s.value.to_value().as_f64()? - x).abs())))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(i, _)| i)
            }
            Widget::Presets { presets, .. } => Some(
                presets
                    .iter()
                    .position(|p| p.matches(cfg))
                    .unwrap_or(presets.len()),
            ),
            Widget::Slider { .. } | Widget::ReadOnly => None,
        }
    }

    /// Does the option hold something other than the original's value? (Never for a presets
    /// row: its options count for themselves.)
    pub fn deviates(&self, cfg: &Value) -> bool {
        self.value(cfg).is_some_and(|v| !self.faithful.matches(v))
    }

    /// The current value as the menu and the summary show it.
    pub fn text(&self, cfg: &Value) -> String {
        let value = self.value(cfg).unwrap_or(&Value::Null);
        if let Some(show) = self.show {
            return show(value);
        }
        let index = self.index(cfg);
        match (self.widget, index) {
            (Widget::Toggle { .. }, Some(i)) => (if i == 1 { "on" } else { "off" }).into(),
            (Widget::Choice(choices), Some(i)) => choices[i].label.into(),
            (Widget::Stops(stops), Some(i)) if stops[i].value.matches(value) => {
                stops[i].label.into()
            }
            (Widget::Presets { presets, .. }, Some(i)) => {
                presets.get(i).map_or("custom", |p| p.label).into()
            }
            _ => plain(value),
        }
    }

    /// Select by index (see [`Spec::index`]). Fails for "custom", which is read back, never
    /// set, and for widgets without selections.
    pub fn set_index(&self, cfg: &mut Value, i: usize) -> Result<(), String> {
        let lit = match self.widget {
            Widget::Toggle { values, .. } => values.get(i).copied(),
            Widget::Choice(choices) => choices.get(i).map(|c| c.value),
            Widget::Stops(stops) => stops.get(i).map(|s| s.value),
            Widget::Presets { presets, .. } => {
                let preset = presets
                    .get(i)
                    .ok_or_else(|| format!("{}: no preset {i}", self.path))?;
                let mut next = cfg.clone();
                for (path, lit) in preset.values {
                    set_existing(&mut next, path, lit.to_value())?;
                }
                *cfg = next;
                return Ok(());
            }
            Widget::Slider { .. } | Widget::ReadOnly => {
                return Err(format!("{}: has no selections", self.path));
            }
        };
        let lit = lit.ok_or_else(|| format!("{}: no selection {i}", self.path))?;
        set_existing(cfg, self.path, lit.to_value())
    }

    /// Set a slider to `x`, clamped to its range and snapped to its steps; a whole number if
    /// the option holds one.
    pub fn set_number(&self, cfg: &mut Value, x: f64) -> Result<(), String> {
        let Widget::Slider { min, max, step } = self.widget else {
            return Err(format!("{}: not a slider", self.path));
        };
        let x = (min + ((x.clamp(min, max) - min) / step).round() * step).clamp(min, max);
        let whole = self.value(cfg).is_some_and(|v| v.is_i64() || v.is_u64());
        let v = if whole {
            Value::from(x.round() as i64)
        } else {
            Value::from(x)
        };
        set_existing(cfg, self.path, v)
    }

    /// Move one notch (`forward`: next, or up): a toggle flips, a choice cycles round, a
    /// presets row cycles through its presets (never landing on "custom"), a slider moves a
    /// step, a stops slider moves to the neighbouring stop. False when nothing changed.
    pub fn step(&self, cfg: &mut Value, forward: bool) -> bool {
        let cycle = |cur: usize, n: usize| {
            if forward {
                (cur + 1) % n
            } else {
                (cur + n - 1) % n
            }
        };
        let to = match self.widget {
            Widget::ReadOnly => return false,
            Widget::Slider { step, .. } => {
                let Some(x) = self.value(cfg).and_then(Value::as_f64) else {
                    return false;
                };
                let before = cfg.clone();
                let delta = if forward { step } else { -step };
                return self.set_number(cfg, x + delta).is_ok() && *cfg != before;
            }
            Widget::Toggle { .. } => 1 - self.index(cfg).unwrap_or(1).min(1),
            Widget::Choice(choices) => match self.index(cfg) {
                Some(i) => cycle(i, choices.len()),
                None => 0,
            },
            Widget::Stops(stops) => match self.index(cfg) {
                Some(i) if forward => (i + 1).min(stops.len() - 1),
                Some(i) => i.saturating_sub(1),
                None => return false,
            },
            Widget::Presets { presets, .. } => match self.index(cfg) {
                Some(i) if i < presets.len() => cycle(i, presets.len()),
                _ if forward => 0,
                _ => presets.len() - 1,
            },
        };
        let before = cfg.clone();
        self.set_index(cfg, to).is_ok() && *cfg != before
    }

    /// Set the option from text, as typed on the command line: a toggle takes `on`/`off`
    /// (or `true`/`false`), a choice, stop or preset takes its label, both in any case
    /// (`Pitch Black` for `PITCH BLACK`); otherwise the text is
    /// read as a JSON value (`30`, `0.5`, `null`, `true`), or else taken as a string (an
    /// enum's serde name or alias). A slider's number must be in its range. The typed config
    /// has the last word: [`edit`] refuses a value its type can't take.
    pub fn set_text(&self, cfg: &mut Value, raw: &str) -> Result<(), String> {
        let label = self.labels().iter().position(|l| same_label(l, raw));
        let index = match self.widget {
            Widget::Toggle { .. } => match raw.to_lowercase().as_str() {
                "on" | "true" => Some(1),
                "off" | "false" => Some(0),
                _ => None,
            },
            Widget::Choice(_) | Widget::Stops(_) => label,
            Widget::Presets { .. } => {
                return match label {
                    Some(i) => self.set_index(cfg, i),
                    None => Err(format!("wants {}", self.words().join("|"))),
                };
            }
            Widget::Slider { .. } | Widget::ReadOnly => None,
        };
        if let Some(i) = index {
            return self.set_index(cfg, i);
        }
        let value = parse_scalar(raw);
        if let Widget::Slider { min, max, .. } = self.widget {
            match value.as_f64() {
                Some(x) if (min..=max).contains(&x) => {}
                _ => {
                    return Err(format!(
                        "wants a number from {} to {}",
                        plain(&Value::from(min)),
                        plain(&Value::from(max))
                    ));
                }
            }
        }
        set_existing(cfg, self.path, value)
    }

    /// The labels a toggle, choice, stops slider or presets row offers, in selection order:
    /// `labels()[i]` names selection `i` of [`Spec::index`] (a toggle's are `off`, `on`).
    /// Empty for the others.
    pub fn labels(&self) -> Vec<&'static str> {
        match self.widget {
            Widget::Toggle { .. } => vec!["off", "on"],
            Widget::Choice(choices) => choices.iter().map(|c| c.label).collect(),
            Widget::Stops(stops) => stops.iter().map(|s| s.label).collect(),
            Widget::Presets { presets, .. } => presets.iter().map(|p| p.label).collect(),
            Widget::Slider { .. } | Widget::ReadOnly => Vec::new(),
        }
    }

    /// The words the command line takes, as the help and messages list them: `on`, `off`
    /// for a toggle (the usual order), else the labels. Empty for the others.
    pub fn words(&self) -> Vec<&'static str> {
        match self.widget {
            Widget::Toggle { .. } => vec!["on", "off"],
            _ => self.labels(),
        }
    }

    /// The flags as the help lists them: `--sky, --no-sky`, `--fog-distance TILES`,
    /// `--anti-aliasing off|msaa|1.5x|2x`; empty without a flag.
    pub fn flags_text(&self) -> String {
        match self.cli {
            Cli::None => String::new(),
            Cli::Switch { on, off } => format!("{on}, {off}"),
            Cli::Value { flag, meta: "" } => {
                format!("{flag} {}", self.words().join("|"))
            }
            Cli::Value { flag, meta } => format!("{flag} {meta}"),
        }
    }

    /// The config paths a menu change to this row writes into the player's file: its own, a
    /// presets row's options, or none when it doesn't persist.
    pub fn written_paths(&self) -> Vec<&'static str> {
        if !self.persists {
            return Vec::new();
        }
        match self.widget {
            Widget::Presets { presets, .. } => {
                let mut paths: Vec<&'static str> = Vec::new();
                for (path, _) in presets.iter().flat_map(|p| p.values) {
                    if !paths.contains(path) {
                        paths.push(path);
                    }
                }
                paths
            }
            _ => vec![self.path],
        }
    }

    /// Every value the table says this option can hold: the original's and each selection's,
    /// a slider's ends.
    fn listed_values(&self) -> Vec<(&'static str, Value)> {
        let own = |lits: &mut dyn Iterator<Item = Lit>| {
            lits.map(|l| (self.path, l.to_value())).collect::<Vec<_>>()
        };
        match self.widget {
            Widget::ReadOnly => own(&mut [self.faithful].into_iter()),
            Widget::Toggle { values, .. } => own(&mut values.into_iter().chain([self.faithful])),
            Widget::Choice(choices) => {
                own(&mut choices.iter().map(|c| c.value).chain([self.faithful]))
            }
            Widget::Stops(stops) => own(&mut stops.iter().map(|s| s.value).chain([self.faithful])),
            Widget::Slider { min, max, .. } => {
                own(&mut [Lit::Float(min), Lit::Float(max), self.faithful].into_iter())
            }
            Widget::Presets { presets, .. } => presets
                .iter()
                .flat_map(|p| p.values.iter().map(|(path, l)| (*path, l.to_value())))
                .collect(),
        }
    }
}

/// The fidelity rollup over a resolved config, with the counts behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rollup {
    pub verdict: Fidelity,
    /// Enhancement and debug options off the original's value.
    pub enhancements: usize,
    /// Cheat options off the original's value.
    pub modifiers: usize,
    /// Patches off the original's value (they never change the verdict).
    pub patches: usize,
}

/// A game's whole table.
#[derive(Debug, Clone, Copy)]
pub struct Registry {
    /// The rows, in menu and summary order.
    pub specs: &'static [Spec],
    /// The groups hidden from the menu (and whose hotkeys are dead) until the menu's advanced
    /// switch is on: debugging, patches, cheats, simulation parameters. The file and the
    /// command line reach them always.
    pub advanced: &'static [&'static str],
}

impl Registry {
    /// The row for `path`.
    pub fn get(&self, path: &str) -> Option<&'static Spec> {
        self.specs.iter().find(|s| s.path == path)
    }

    /// Is `spec` in an advanced group?
    pub fn is_advanced(&self, spec: &Spec) -> bool {
        self.advanced.contains(&spec.group)
    }

    /// Roll a resolved config up into one verdict: any cheat off the original's value makes
    /// the run [`Fidelity::Modified`]; else any enhancement or debug view makes it
    /// [`Fidelity::Enhanced`]; preferences never count, patches are counted apart.
    pub fn rollup(&self, cfg: &Value) -> Rollup {
        let (mut enhancements, mut modifiers, mut patches) = (0, 0, 0);
        for spec in self.specs.iter().filter(|s| s.deviates(cfg)) {
            match spec.class {
                Class::Preference => {}
                Class::Enhancement | Class::Debug => enhancements += 1,
                Class::Cheat => modifiers += 1,
                Class::Patch => patches += 1,
            }
        }
        let verdict = if modifiers > 0 {
            Fidelity::Modified
        } else if enhancements > 0 {
            Fidelity::Enhanced
        } else {
            Fidelity::Faithful
        };
        Rollup {
            verdict,
            enhancements,
            modifiers,
            patches,
        }
    }

    /// Prove the table against the game's config `C`; every problem found, or Ok. Run it
    /// from a test in the game. `internal`: config paths (and everything under them) that are
    /// deliberately not options in the table (a game-data location, key maps, the menu's own
    /// state).
    ///
    /// Checks: paths are unique and exist in `C::default()`; every listed value (the
    /// original's, each selection, a slider's ends, each preset's) can be written and reads
    /// back as itself; each toggle's and choice's default and original value are among its
    /// selections; each preset reads back as itself; no two selections of a row share a
    /// label (case aside, as the command line reads them); flags are well formed and
    /// unique; every advanced group has rows; every option of `C` is in the table or under
    /// an `internal` path.
    pub fn check<C: Serialize + DeserializeOwned + Default>(
        &self,
        internal: &[&str],
    ) -> Result<(), Vec<String>> {
        let base = snapshot(&C::default());
        let mut problems = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        for spec in self.specs {
            let p = spec.path;
            if seen.contains(&p) {
                problems.push(format!("{p}: listed twice"));
            }
            seen.push(p);
            if !spec.is_virtual() && get(&base, p).is_none() {
                problems.push(format!("{p}: not in the config"));
                continue;
            }
            for (path, want) in spec.listed_values() {
                if let Err(e) = round_trip::<C>(&base, path, &want) {
                    problems.push(format!("{p}: {e}"));
                }
            }
            match spec.widget {
                Widget::Choice([]) => problems.push(format!("{p}: no selections")),
                Widget::Stops([]) => problems.push(format!("{p}: no selections")),
                Widget::Toggle { .. } | Widget::Choice(_) => {
                    if spec.index(&base).is_none() {
                        problems.push(format!(
                            "{p}: the default {} is none of its selections",
                            plain(get(&base, p).unwrap_or(&Value::Null))
                        ));
                    }
                    let mut faithful = base.clone();
                    if set_existing(&mut faithful, p, spec.faithful.to_value()).is_ok()
                        && spec.index(&faithful).is_none()
                    {
                        problems.push(format!(
                            "{p}: the original's value is none of its selections"
                        ));
                    }
                }
                Widget::Slider { min, max, step } if !(min < max && step > 0.0) => {
                    problems.push(format!("{p}: a slider needs min < max and a step above 0"));
                }
                Widget::Presets { presets, .. } => {
                    for (i, preset) in presets.iter().enumerate() {
                        let mut cfg = base.clone();
                        if spec.set_index(&mut cfg, i).is_ok() && spec.index(&cfg) != Some(i) {
                            problems.push(format!(
                                "{p}: preset {} reads back as another",
                                preset.label
                            ));
                        }
                    }
                    if let Lit::Str(name) = spec.faithful
                        && !presets.iter().any(|pr| pr.label == name)
                    {
                        problems.push(format!("{p}: no preset named {name}"));
                    }
                }
                _ => {}
            }
        }
        for spec in self
            .specs
            .iter()
            .filter(|s| !matches!(s.widget, Widget::Toggle { .. }))
        {
            let labels = spec.labels();
            for (i, l) in labels.iter().enumerate() {
                if labels[..i].iter().any(|m| same_label(l, m)) {
                    problems.push(format!("{}: two selections labelled {l:?}", spec.path));
                }
            }
        }
        let mut flags: Vec<&str> = Vec::new();
        for spec in self.specs {
            let p = spec.path;
            let own = match spec.cli {
                Cli::None => vec![],
                Cli::Switch { on, off } => {
                    if !matches!(spec.widget, Widget::Toggle { .. }) {
                        problems.push(format!(
                            "{p}: a switch flag on an option that isn't a toggle"
                        ));
                    }
                    vec![on, off]
                }
                Cli::Value { flag, meta } => {
                    if meta.is_empty() && spec.labels().is_empty() {
                        problems.push(format!("{p}: {flag} needs a name for its value"));
                    }
                    vec![flag]
                }
            };
            for flag in own {
                if !flag.starts_with("--") || flag.contains([' ', '=']) {
                    problems.push(format!("{p}: {flag:?} is not a --flag"));
                }
                if flag == "--set" || flags.contains(&flag) {
                    problems.push(format!("{p}: {flag} is taken"));
                }
                flags.push(flag);
            }
        }
        for group in self.advanced {
            if !self.specs.iter().any(|s| s.group == *group) {
                problems.push(format!("advanced group {group:?} has no options"));
            }
        }
        let mut leaves = Vec::new();
        collect_leaves(&base, String::new(), &mut leaves);
        let under = |leaf: &str, path: &str| {
            leaf == path || leaf.strip_prefix(path).is_some_and(|r| r.starts_with('.'))
        };
        for leaf in leaves {
            let listed = self
                .specs
                .iter()
                .filter(|s| !s.is_virtual())
                .any(|s| under(&leaf, s.path));
            if !listed && !internal.iter().any(|i| under(&leaf, i)) {
                problems.push(format!("{leaf}: an option in the config, not in the table"));
            }
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems)
        }
    }
}

/// The config as a value tree, to read options from.
pub fn snapshot<C: Serialize>(cfg: &C) -> Value {
    serde_json::to_value(cfg).expect("the config serializes")
}

/// Change the config through its value tree: `f` edits the tree, which then becomes the
/// typed config again. If `f` fails, or the tree no longer fits the config's types, `cfg` is
/// left as it was.
///
/// Each call is a whole round trip (serialize, edit, deserialize): right for a change a
/// player makes, not for anything that runs every frame. A menu that draws from the values
/// should take one [`snapshot`] per change, not one per frame.
///
/// For example, a menu's "next" on a row: `edit(&mut cfg, |v| Ok(spec.step(v, true)))`.
pub fn edit<C: Serialize + DeserializeOwned, R>(
    cfg: &mut C,
    f: impl FnOnce(&mut Value) -> Result<R, String>,
) -> Result<R, String> {
    let mut v = snapshot(cfg);
    let r = f(&mut v)?;
    *cfg = serde_json::from_value(v).map_err(|e| e.to_string())?;
    Ok(r)
}

/// The value at dotted `path`.
pub fn get<'v>(root: &'v Value, path: &str) -> Option<&'v Value> {
    path.split('.').try_fold(root, |v, seg| v.get(seg))
}

/// Replace the value at dotted `path`, which must exist (an option of the config).
pub fn set_existing(root: &mut Value, path: &str, value: Value) -> Result<(), String> {
    let slot = path
        .split('.')
        .try_fold(root, |v, seg| v.get_mut(seg))
        .ok_or_else(|| format!("no option {path} in the config"))?;
    *slot = value;
    Ok(())
}

/// Two values agree; numbers within a slider step's rounding (an `f32` through JSON is not
/// exact).
fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-3,
        _ => a == b,
    }
}

/// Do two labels name the same selection? Case doesn't matter.
fn same_label(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Text as a value: JSON when it parses as JSON (`30`, `0.5`, `true`, `null`), else a string.
pub fn parse_scalar(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_string()))
}

/// A value as plain text: strings without quotes, null as `unset`.
pub fn plain(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "unset".into(),
        other => other.to_string(),
    }
}

/// Write `want` at `path` in a copy of `base`, through the typed config and back: it must
/// read back as itself.
fn round_trip<C: Serialize + DeserializeOwned>(
    base: &Value,
    path: &str,
    want: &Value,
) -> Result<(), String> {
    let mut v = base.clone();
    set_existing(&mut v, path, want.clone())?;
    let c: C = serde_json::from_value(v).map_err(|e| format!("{path} = {want}: {e}"))?;
    let back = snapshot(&c);
    match get(&back, path) {
        Some(got) if same(want, got) => Ok(()),
        got => Err(format!(
            "{path} = {want} reads back as {}",
            got.map_or("nothing".into(), Value::to_string)
        )),
    }
}

/// The dotted paths of every non-object value under `v`.
fn collect_leaves(v: &Value, prefix: String, out: &mut Vec<String>) {
    match v {
        Value::Object(o) if !o.is_empty() => {
            for (k, child) in o {
                let path = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                collect_leaves(child, path, out);
            }
        }
        _ if !prefix.is_empty() => out.push(prefix),
        _ => {}
    }
}
