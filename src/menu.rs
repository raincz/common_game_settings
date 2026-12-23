//! The menu model: what an options menu needs to list, show and change the options, without
//! drawing anything. Each game draws it its own way (geometry, fonts, ink); the rows, their
//! state, the help texts and every change come from here, so the menu stays a view over the
//! table.
//!
//! - **Tabs** are the table's domains, in the game's order and with its titles.
//! - **Rows** of a tab ([`Menu::rows`]): a heading per group (its last part, uppercased; none
//!   where it would only repeat the tab's title), the group's options, and optionally a
//!   binding section (headings per action group, a row per listed action, a reset row) after
//!   a chosen group. Advanced groups are left out while the advanced switch is off; the game
//!   can hide rows of its own (an option that only means something with a gamepad).
//! - **Row state:** *live* (changeable now: not read-only, not a startup option during
//!   play, not pinned by a session rule), *changed* (off the code's default: draw it
//!   bright, the default quiet), the help (the option's text and the current choice's), and
//!   which selection is the original's ([`faithful_index`]), for a menu that marks it.
//! - **Changes:** a gamepad's navigation ([`Menu::navigate`]), a click on a toggle or
//!   choice ([`Spec::step`]), a drag along a slider ([`slide`]). Each reports what changed;
//!   the game applies it and persists [`Spec::written_paths`].

use crate::bindings::{Action, Layout};
use crate::registry::{Mutability, Registry, Spec, Widget};
use serde_json::Value;

/// One menu tab: a domain of the table.
#[derive(Debug, Clone, Copy)]
pub struct Tab {
    pub domain: &'static str,
    pub title: &'static str,
    /// Where this tab carries the binding section: after this group's rows, or at the end
    /// with `Some("")`; `None`, not on this tab.
    pub bindings_after: Option<&'static str>,
}

/// A game's whole menu: the table, the tabs, and the binding section's device.
#[derive(Debug, Clone, Copy)]
pub struct Menu {
    pub registry: &'static Registry,
    pub tabs: &'static [Tab],
    /// The device whose listed actions make the binding section's rows (other devices'
    /// bindings show as more columns of the same rows).
    pub bindings: Option<&'static Layout>,
    /// Put before each action group's heading (`"KEYS: "`).
    pub bindings_prefix: &'static str,
}

/// One row of a tab. Rows compare by option path and action id (unique in a checked table).
#[derive(Debug, Clone)]
pub enum Row {
    /// A group heading; `advanced` when the group is one of the advanced ones.
    Heading {
        text: String,
        advanced: bool,
    },
    Option(&'static Spec),
    /// An action of the binding section.
    Action(&'static Action),
    /// The binding section's reset row.
    Reset,
}

impl PartialEq for Row {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Row::Heading {
                    text: a,
                    advanced: x,
                },
                Row::Heading {
                    text: b,
                    advanced: y,
                },
            ) => a == b && x == y,
            (Row::Option(a), Row::Option(b)) => a.path == b.path,
            (Row::Action(a), Row::Action(b)) => a.id == b.id,
            (Row::Reset, Row::Reset) => true,
            _ => false,
        }
    }
}

/// What a row may do right now, from the game's situation.
pub struct View<'a> {
    /// The menu's advanced switch.
    pub advanced: bool,
    /// The game is being played: startup options are locked.
    pub in_play: bool,
    /// Rows the game doesn't offer now (an option that needs a connected gamepad).
    pub hidden: &'a dyn Fn(&Spec) -> bool,
    /// Config paths a session holds fixed (a network game's host rules): their rows are
    /// locked, and a presets row is locked when any of its options is.
    pub pinned: &'a dyn Fn(&str) -> bool,
}

fn never_spec(_: &Spec) -> bool {
    false
}

fn never_path(_: &str) -> bool {
    false
}

impl View<'static> {
    /// Nothing hidden, nothing pinned.
    pub fn new(advanced: bool, in_play: bool) -> Self {
        View {
            advanced,
            in_play,
            hidden: &never_spec,
            pinned: &never_path,
        }
    }
}

/// Where a gamepad's focus is: the tab bar, a row (an index into [`Menu::rows`]; headings
/// never take it), or the advanced switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Tabs,
    Row(usize),
    Advanced,
}

/// The menu's navigation state: the open tab, and the gamepad's focus (`None` while the
/// pointer is in use).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cursor {
    pub tab: usize,
    pub focus: Option<Focus>,
}

/// One gamepad step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    Press,
    Back,
}

/// What a step asks of the game. Compares like [`Row`].
#[derive(Debug, Clone, Copy)]
pub enum NavOut {
    None,
    /// The option changed in the config: apply it, persist its written paths.
    Changed(&'static Spec),
    /// Wait for an input to bind to this action.
    Capture(&'static Action),
    /// The binding section's reset row was pressed.
    Reset,
    /// The advanced switch was pressed: flip it.
    Advanced,
    /// Back out of the tab bar: close the menu.
    Close,
}

impl PartialEq for NavOut {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (NavOut::Changed(a), NavOut::Changed(b)) => a.path == b.path,
            (NavOut::Capture(a), NavOut::Capture(b)) => a.id == b.id,
            (a, b) => {
                std::mem::discriminant(a) == std::mem::discriminant(b)
                    && !matches!(a, NavOut::Changed(_) | NavOut::Capture(_))
            }
        }
    }
}

impl Menu {
    /// Tab `tab`'s rows, in order.
    pub fn rows(&self, tab: usize, view: &View) -> Vec<Row> {
        let Some(t) = self.tabs.get(tab) else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        let mut done = t.bindings_after.is_none();
        let mut group = None;
        for spec in self.registry.specs.iter().filter(|s| s.domain == t.domain) {
            let advanced = self.registry.is_advanced(spec);
            if (advanced && !view.advanced) || (view.hidden)(spec) {
                continue;
            }
            if !done && group.is_some() && group == t.bindings_after && group != Some(spec.group) {
                self.binding_rows(&mut rows);
                done = true;
            }
            if group != Some(spec.group) {
                group = Some(spec.group);
                let tail = spec.group.rsplit('·').next().unwrap_or(spec.group).trim();
                let text = tail.to_uppercase();
                if text != t.title {
                    rows.push(Row::Heading { text, advanced });
                }
            }
            rows.push(Row::Option(spec));
        }
        if !done {
            self.binding_rows(&mut rows);
        }
        rows
    }

    fn binding_rows(&self, rows: &mut Vec<Row>) {
        let Some(layout) = self.bindings else {
            return;
        };
        let mut group = None;
        for a in layout.listed() {
            if group != Some(a.group) {
                group = Some(a.group);
                rows.push(Row::Heading {
                    text: format!("{}{}", self.bindings_prefix, a.group.to_uppercase()),
                    advanced: false,
                });
            }
            rows.push(Row::Action(a));
        }
        rows.push(Row::Reset);
    }

    /// Can the option change from the menu now?
    pub fn live(&self, spec: &Spec, view: &View) -> bool {
        let pinned = match spec.widget {
            Widget::Presets { presets, .. } => presets
                .iter()
                .flat_map(|p| p.values)
                .any(|(path, _)| (view.pinned)(path)),
            _ => (view.pinned)(spec.path),
        };
        let locked = matches!(spec.widget, Widget::ReadOnly)
            || (view.in_play && spec.mutability == Mutability::Startup)
            || pinned;
        !locked
    }

    fn focusable(&self, row: &Row, view: &View) -> bool {
        match row {
            Row::Heading { .. } => false,
            Row::Option(spec) => self.live(spec, view),
            Row::Action(_) | Row::Reset => true,
        }
    }

    /// One gamepad step. The focus walks three levels: the tab bar (left and right switch
    /// tabs, down or press enter the rows, back closes), the rows (up and down between live
    /// rows, left and right step a value, press flips a toggle or steps a choice or starts a
    /// capture on an action row; back returns to the tab bar), and past the last row the
    /// advanced switch. The first step while the pointer is in use only shows the focus, on
    /// the tab bar. Keeping the focused row on screen is the game's (it knows the geometry).
    pub fn navigate(&self, cur: &mut Cursor, cfg: &mut Value, view: &View, nav: Nav) -> NavOut {
        let rows = self.rows(cur.tab, view);
        let live: Vec<usize> = (0..rows.len())
            .filter(|&i| self.focusable(&rows[i], view))
            .collect();
        let ntabs = self.tabs.len().max(1);
        let Some(focus) = cur.focus else {
            if nav == Nav::Back {
                return NavOut::Close;
            }
            cur.focus = Some(Focus::Tabs);
            return NavOut::None;
        };
        let mut out = NavOut::None;
        let next = match (focus, nav) {
            (Focus::Tabs, Nav::Left | Nav::Up) => {
                cur.tab = (cur.tab + ntabs - 1) % ntabs;
                Focus::Tabs
            }
            (Focus::Tabs, Nav::Right) => {
                cur.tab = (cur.tab + 1) % ntabs;
                Focus::Tabs
            }
            (Focus::Tabs, Nav::Down | Nav::Press) => {
                live.first().map_or(Focus::Advanced, |&r| Focus::Row(r))
            }
            (Focus::Tabs, Nav::Back) => {
                cur.focus = None;
                return NavOut::Close;
            }
            (Focus::Row(r), Nav::Up) => live
                .iter()
                .rev()
                .find(|&&x| x < r)
                .map_or(Focus::Tabs, |&p| Focus::Row(p)),
            (Focus::Row(r), Nav::Down) => live
                .iter()
                .find(|&&x| x > r)
                .map_or(Focus::Advanced, |&n| Focus::Row(n)),
            (Focus::Row(r), Nav::Left | Nav::Right | Nav::Press) => {
                match rows.get(r) {
                    Some(Row::Option(spec)) if self.live(spec, view) => {
                        // Press on a slider does nothing (left and right move it).
                        let sliding =
                            matches!(spec.widget, Widget::Slider { .. } | Widget::Stops(_));
                        if (nav != Nav::Press || !sliding) && spec.step(cfg, nav != Nav::Left) {
                            out = NavOut::Changed(spec);
                        }
                    }
                    Some(Row::Action(a)) if nav == Nav::Press => out = NavOut::Capture(a),
                    Some(Row::Reset) if nav == Nav::Press => out = NavOut::Reset,
                    _ => {}
                }
                focus
            }
            (Focus::Row(_) | Focus::Advanced, Nav::Back) => Focus::Tabs,
            (Focus::Advanced, Nav::Up) => live.last().map_or(Focus::Tabs, |&r| Focus::Row(r)),
            (Focus::Advanced, Nav::Press | Nav::Left | Nav::Right) => {
                out = NavOut::Advanced;
                focus
            }
            (Focus::Advanced, Nav::Down) => focus,
        };
        cur.focus = Some(next);
        out
    }
}

/// Is the option off the code's default (`defaults`: the snapshot of `Config::default()`)?
/// The menu draws a changed value bright and a default one quiet.
pub fn changed(spec: &Spec, cfg: &Value, defaults: &Value) -> bool {
    spec.text(cfg) != spec.text(defaults)
}

/// The hover text for the current choice: a toggle's or choice's own text, a preset's, or
/// the presets row's "custom" text. None for the other widgets.
pub fn selection_help(spec: &Spec, cfg: &Value) -> Option<&'static str> {
    let i = spec.index(cfg)?;
    match spec.widget {
        Widget::Toggle { help, .. } => help.get(i).copied(),
        Widget::Choice(choices) => choices.get(i).map(|c| c.help),
        Widget::Presets { presets, custom } => Some(presets.get(i).map_or(custom, |p| p.help)),
        _ => None,
    }
    .filter(|h| !h.is_empty())
}

/// Which selection is the original game's ([`Spec::faithful`]), for a menu that marks it
/// (`OFF (RETAIL)`): a toggle's 0 (off) or 1 (on), a choice's, stop's or preset's index.
/// None for sliders, read-only options, and an original value that is none of them.
pub fn faithful_index(spec: &Spec) -> Option<usize> {
    let v = spec.faithful.to_value();
    match spec.widget {
        Widget::Toggle { values, .. } => values.iter().position(|l| l.matches(&v)),
        Widget::Choice(choices) => choices.iter().position(|c| c.value.matches(&v)),
        Widget::Stops(stops) => stops.iter().position(|s| s.value.matches(&v)),
        Widget::Presets { presets, .. } => presets.iter().position(|p| v.as_str() == Some(p.label)),
        Widget::Slider { .. } | Widget::ReadOnly => None,
    }
}

/// Set a slider or stops slider from a position along its track, `frac` from 0 (left) to
/// 1 (right): a slider to the nearest step, stops to the nearest stop. True when the value
/// changed.
pub fn slide(spec: &Spec, cfg: &mut Value, frac: f64) -> bool {
    let frac = frac.clamp(0.0, 1.0);
    let before = cfg.clone();
    let ok = match spec.widget {
        Widget::Slider { min, max, .. } => spec.set_number(cfg, min + frac * (max - min)).is_ok(),
        Widget::Stops(stops) if !stops.is_empty() => {
            let k = (frac * (stops.len() - 1) as f64).round() as usize;
            spec.set_index(cfg, k).is_ok()
        }
        _ => false,
    };
    ok && *cfg != before
}

/// Where a slider's or stops slider's value sits along its track, 0 to 1 (for drawing the
/// thumb); None for the other widgets.
pub fn track_position(spec: &Spec, cfg: &Value) -> Option<f64> {
    match spec.widget {
        Widget::Slider { min, max, .. } => {
            let x = spec.value(cfg)?.as_f64()?;
            Some(((x - min) / (max - min)).clamp(0.0, 1.0))
        }
        Widget::Stops(stops) if stops.len() > 1 => {
            Some(spec.index(cfg)? as f64 / (stops.len() - 1) as f64)
        }
        Widget::Stops(_) => Some(0.0),
        _ => None,
    }
}
