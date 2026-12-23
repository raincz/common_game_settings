//! The command line: options set for one run, the generated `--help`, and the options
//! summary.
//!
//! **Overrides.** Every option can be set for one run with `--set path=value`, and an option
//! with its own flag ([`Cli`]) by that flag. [`Overrides::take`] slots into the game's own
//! argument loop, claiming the arguments that are option flags and leaving the rest to the
//! game; [`Overrides::apply`] then sets them in the loaded config, in the order given (a
//! later flag wins). Overrides are never written to the player's file: the file only ever
//! receives the one option a menu change persists.
//!
//! **Help.** The game lays out its `--help` in sections. An entry is either its own (a flag
//! the game parses itself, with its text) or an option of the table, whose flags and text
//! come from its row, so the help and the menu never drift apart. [`check_help`] proves the
//! layout: every option flag listed once, every line within the width.
//!
//! **Summary.** [`summary`] lists every option under its group: the current value, the
//! choices with the original's marked `*`, and how to reach it (hotkey, flag, path).

use crate::menu::faithful_index;
use crate::registry::{Cli, Registry, Spec, Widget, edit, parse_scalar, plain, set_existing};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// The terminal width the help is laid out for.
pub const WIDTH: usize = 80;
/// The column the help's explanations start at.
const TEXT_COL: usize = 28;

/// Options set on the command line, for one run.
#[derive(Debug, Clone, Default)]
pub struct Overrides {
    sets: Vec<Set>,
}

#[derive(Debug, Clone)]
struct Set {
    /// The argument as given, for messages (`--fog-distance 30`).
    origin: String,
    path: String,
    raw: String,
}

impl Overrides {
    /// Offer one argument. True when it is an option's flag or `--set` (its value, if it
    /// takes one, is taken from `rest`, or from `--flag=value`); false when it isn't one,
    /// for the game to handle. Fails when a flag's value is missing.
    pub fn take(
        &mut self,
        registry: &Registry,
        arg: &str,
        rest: &mut dyn Iterator<Item = String>,
    ) -> Result<bool, String> {
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ => (arg, None),
        };
        let mut value = |what: &str| {
            inline
                .clone()
                .or_else(|| rest.next())
                .ok_or_else(|| format!("{name} needs {what}"))
        };
        if name == "--set" {
            let set = value("path=value")?;
            let (path, raw) = set
                .split_once('=')
                .ok_or_else(|| format!("--set {set}: wants path=value"))?;
            self.sets.push(Set {
                origin: format!("--set {set}"),
                path: path.to_string(),
                raw: raw.to_string(),
            });
            return Ok(true);
        }
        for spec in registry.specs {
            let raw = match spec.cli {
                Cli::Switch { on, off } if inline.is_none() && (name == on || name == off) => {
                    (if name == on { "on" } else { "off" }).to_string()
                }
                Cli::Value { flag, meta } if name == flag => {
                    let what = if meta.is_empty() {
                        spec.words().join("|")
                    } else {
                        meta.to_string()
                    };
                    value(&what)?
                }
                _ => continue,
            };
            let origin = match spec.cli {
                Cli::Value { .. } => format!("{name} {raw}"),
                _ => name.to_string(),
            };
            self.sets.push(Set {
                origin,
                path: spec.path.to_string(),
                raw,
            });
            return Ok(true);
        }
        Ok(false)
    }

    /// Set the overrides in the loaded config, in order. The first one that fails stops
    /// with a message naming it; the config keeps the ones before it.
    ///
    /// Each override is a round trip through the typed config, two when the text as typed
    /// fails and the lower-case retry runs. Fine once at startup; keep the retry here, out
    /// of anything that runs often.
    pub fn apply<C: Serialize + DeserializeOwned>(
        &self,
        registry: &Registry,
        cfg: &mut C,
    ) -> Result<(), String> {
        for set in &self.sets {
            let spec = registry.get(&set.path);
            let try_set = |cfg: &mut C, raw: &str| {
                edit(cfg, |v| match spec {
                    Some(spec) => spec.set_text(v, raw),
                    None => set_existing(v, &set.path, parse_scalar(raw)),
                })
            };
            // Any case, for an enum's own names and aliases too (`MC1` for `mc1`): the
            // text as typed first (a path keeps its case), then in lower case.
            let lower = set.raw.to_lowercase();
            try_set(cfg, &set.raw)
                .or_else(|e| {
                    if lower != set.raw {
                        try_set(cfg, &lower).map_err(|_| e)
                    } else {
                        Err(e)
                    }
                })
                .map_err(|e| match spec {
                    // A choice-like option gets its choices, not serde's variant names.
                    Some(spec) if !spec.words().is_empty() && !e.starts_with("wants") => {
                        let or_number = if matches!(spec.widget, Widget::Stops(_)) {
                            "a number or "
                        } else {
                            ""
                        };
                        format!(
                            "{}: wants {or_number}{}",
                            set.origin,
                            spec.words().join("|")
                        )
                    }
                    _ => format!("{}: {e}", set.origin),
                })?;
        }
        Ok(())
    }

    /// The paths set, in order (a menu may mark them as set for this run).
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.sets.iter().map(|s| s.path.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.sets.is_empty()
    }
}

/// A section of the help.
#[derive(Debug, Clone, Copy)]
pub struct Section {
    pub title: &'static str,
    /// A line under the title, wrapped.
    pub note: Option<&'static str>,
    pub entries: &'static [Entry],
}

/// One entry of the help.
#[derive(Debug, Clone, Copy)]
pub enum Entry {
    /// A flag the game parses itself: `flags` as shown (`--level GAME:N`) and its text.
    Own {
        flags: &'static str,
        text: &'static str,
    },
    /// The option at this path: its flags and help text come from its row.
    Option(&'static str),
    /// `--set PATH=VALUE`, with the standard text; its example is the table's first toggle
    /// outside the advanced groups.
    Set,
}

const SET_FLAGS: &str = "--set PATH=VALUE";
const SET_TEXT: &str = "Set any option for this run only, by its path in the config file";

/// The `--set` entry's text, its example taken from the game's own table: its first toggle
/// outside the advanced groups (`path=off`), so the example is always a real path of that
/// game.
fn set_text(registry: &Registry) -> String {
    let toggles = || {
        registry
            .specs
            .iter()
            .filter(|s| matches!(s.widget, Widget::Toggle { .. }))
    };
    // Not a debug or cheat option, where the game has another.
    let example = toggles()
        .find(|s| !registry.is_advanced(s))
        .or_else(|| toggles().next())
        .map(|s| format!(" (for example {}=off)", s.path))
        .unwrap_or_default();
    format!("{SET_TEXT}{example}. Repeatable.")
}

impl Entry {
    /// The flags and text, `None` for an option the table lacks.
    fn parts(&self, registry: &Registry) -> Option<(String, String)> {
        match *self {
            Entry::Own { flags, text } => Some((flags.to_string(), text.to_string())),
            Entry::Option(path) => registry
                .get(path)
                .map(|s| (s.flags_text(), s.help.to_string())),
            Entry::Set => Some((SET_FLAGS.to_string(), set_text(registry))),
        }
    }
}

/// Word-wrap `text` to `width` columns.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// The whole help for a `width`-column terminal: `intro` as given (name, usage, a word on
/// where settings live), then the sections. Each entry's flags start at column 2 and its
/// text at column 28, wrapped; flags too long to share a row get their own.
pub fn render(registry: &Registry, intro: &str, sections: &[Section], width: usize) -> String {
    let mut out = String::from(intro);
    let body = width.saturating_sub(TEXT_COL).max(20);
    let indent = " ".repeat(TEXT_COL);
    for section in sections {
        out.push('\n');
        out.push_str(section.title);
        out.push('\n');
        if let Some(note) = section.note {
            for line in wrap(note, width - 2) {
                out.push_str(&format!("  {line}\n"));
            }
        }
        for entry in section.entries {
            let (flags, text) = entry.parts(registry).unwrap_or_default();
            let lines = wrap(&text, body);
            let head = format!("  {flags}");
            if head.chars().count() + 2 <= TEXT_COL {
                let first = lines.first().map(String::as_str).unwrap_or("");
                out.push_str(&format!("{head:<TEXT_COL$}{first}\n"));
                for line in lines.iter().skip(1) {
                    out.push_str(&format!("{indent}{line}\n"));
                }
            } else {
                out.push_str(&head);
                out.push('\n');
                for line in &lines {
                    out.push_str(&format!("{indent}{line}\n"));
                }
            }
        }
    }
    out
}

/// Prove a help layout against the table; every problem found, or Ok. Run it from a test in
/// the game: every [`Entry::Option`] is a row with a flag and a text, every row with a flag
/// is listed exactly once, and every line of the help fits [`WIDTH`].
pub fn check_help(
    registry: &Registry,
    intro: &str,
    sections: &[Section],
) -> Result<(), Vec<String>> {
    let mut problems = Vec::new();
    let listed: Vec<&str> = sections
        .iter()
        .flat_map(|s| s.entries)
        .filter_map(|e| match e {
            Entry::Option(path) => Some(*path),
            _ => None,
        })
        .collect();
    for path in &listed {
        match registry.get(path) {
            None => problems.push(format!("{path}: in the help, not in the table")),
            Some(s) if s.cli == Cli::None => {
                problems.push(format!("{path}: in the help with no flag"))
            }
            Some(s) if s.help.is_empty() => problems.push(format!("{path}: no help text")),
            Some(_) => {}
        }
        if listed.iter().filter(|p| *p == path).count() > 1 {
            problems.push(format!("{path}: listed more than once"));
        }
    }
    for spec in registry.specs.iter().filter(|s| s.cli != Cli::None) {
        if !listed.contains(&spec.path) {
            problems.push(format!(
                "{}: {} missing from the help",
                spec.path,
                spec.flags_text()
            ));
        }
    }
    for line in render(registry, intro, sections, WIDTH).lines() {
        if line.chars().count() > WIDTH {
            problems.push(format!("too wide: {line:?}"));
        }
    }
    problems.sort();
    problems.dedup();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// The original's value as text: the game's `show`, a stop's or choice's label, else plain.
fn faithful_text(spec: &Spec) -> String {
    let v = spec.faithful.to_value();
    if let Some(show) = spec.show {
        return show(&v);
    }
    match spec.widget {
        Widget::Choice(choices) => choices
            .iter()
            .find(|c| c.value.matches(&v))
            .map(|c| c.label),
        Widget::Stops(stops) => stops.iter().find(|s| s.value.matches(&v)).map(|s| s.label),
        _ => None,
    }
    .map_or_else(|| plain(&v), str::to_string)
}

/// The parenthesised choices, the original's marked `*`: `(*on, off)`,
/// `(*classic, enhanced)`, or `(faithful 20 tiles)` for the rest.
fn choices_hint(spec: &Spec) -> String {
    let marked = |labels: Vec<&str>, faithful: Option<usize>| {
        let inner: Vec<String> = labels
            .iter()
            .enumerate()
            .map(|(i, l)| {
                if Some(i) == faithful {
                    format!("*{l}")
                } else {
                    l.to_string()
                }
            })
            .collect();
        format!("({})", inner.join(", "))
    };
    // One lookup with the menu's mark, so the two never disagree.
    let faithful = faithful_index(spec);
    match spec.widget {
        Widget::Toggle { .. } => match faithful {
            Some(1) => "(*on, off)".into(),
            Some(_) => "(*off, on)".into(),
            None => "(on, off)".into(),
        },
        Widget::Choice(_) => marked(spec.labels(), faithful),
        Widget::Presets { .. } => {
            let mut labels = spec.labels();
            labels.push("custom");
            marked(labels, faithful)
        }
        _ => format!("(faithful {})", faithful_text(spec)),
    }
}

/// How to reach an option: `[key F6 | --sky, --no-sky | render.sky]`.
fn reach_hint(spec: &Spec) -> String {
    let mut parts = Vec::new();
    if let Some(k) = spec.key {
        parts.push(format!("key {k}"));
    }
    if spec.cli != Cli::None {
        parts.push(spec.flags_text());
    }
    parts.push(spec.path.to_string());
    format!("[{}]", parts.join(" | "))
}

/// Every option under its group heading: a `•` where it differs from the original, its
/// label, current value, choices (the original's marked `*`) and how to reach it; options
/// read only at start are marked `(startup)`. One option per line, columns aligned.
pub fn summary(registry: &Registry, cfg: &Value) -> String {
    let rows: Vec<(&Spec, String, String)> = registry
        .specs
        .iter()
        .map(|s| (s, s.text(cfg), choices_hint(s)))
        .collect();
    let val_w = rows
        .iter()
        .map(|r| r.1.chars().count())
        .max()
        .unwrap_or(0)
        .max(6);
    let hint_w = rows.iter().map(|r| r.2.chars().count()).max().unwrap_or(0);
    let mut out = String::new();
    let mut group = None;
    for (spec, value, hint) in &rows {
        if group != Some(spec.group) {
            out.push_str(&spec.group.to_uppercase());
            out.push('\n');
            group = Some(spec.group);
        }
        let mark = if spec.deviates(cfg) { "•" } else { " " };
        let startup = if spec.mutability == crate::registry::Mutability::Startup {
            "  (startup)"
        } else {
            ""
        };
        out.push_str(&format!(
            "  {mark} {label:<20} {value:<val_w$}  {hint:<hint_w$}  {reach}{startup}\n",
            label = spec.label,
            reach = reach_hint(spec),
        ));
    }
    out
}
