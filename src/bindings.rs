//! Input bindings as options: a table of the game's actions, and for each input device a
//! map from action to its bindings, kept in the config like any other option.
//!
//! **Inputs are names.** A binding is spelled `[Mod+]…<input>`: `KeyW`, `Shift+KeyL`,
//! `Mouse:Left`, `View+North`. The library never sees a key code: the game's [`Layout`]
//! says which input names exist, which modifiers there are (`Shift`, `Ctrl`, `Alt` for a
//! keyboard; a layer button for a gamepad), and how each name reads in the menu. So any
//! windowing or input library works, and each device gets its own layout.
//!
//! **In the file** a device's map is an object at its config path (`controls.keymap`):
//! `{ "<action id>": ["<binding>", …], … }`. It is an option subtree like any other: a
//! change to one action persists that action's key only (absent or set), and resetting the
//! bindings unsets the whole path. Reading it, unknown actions and unreadable bindings are
//! skipped with a note, and actions the file doesn't name keep their defaults, as does an
//! action whose list named bindings of which none can be used (an explicit `[]` unbinds).
//!
//! **Rules.**
//! - A binding belongs to one action: assigning it takes it off whichever action had it.
//! - A *fixed* action keeps its shipped bindings: it isn't listed, isn't saved, and its
//!   bindings can't be given to another action (runtime toggles that already show their key
//!   beside their option, for instance).
//! - Resolving a press: the action bound to exactly that input and modifier set first; else
//!   a [`ModRule::Tolerant`] action bound to the bare input, so you keep flying with Shift
//!   held while a bare-letter toggle can never shadow a Shift chord.

use serde::de::{Deserialize, Deserializer};
use serde::ser::{Serialize, Serializer};
use std::collections::BTreeMap;
use std::marker::PhantomData;

/// How an action is driven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Live while a bound input is held.
    Hold,
    /// Fires once per press.
    Press,
}

/// How an action meets modifiers it wasn't bound with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModRule {
    /// Its bare binding answers under any modifiers (holds, casts, quick slots).
    Tolerant,
    /// Only its exact modifier set answers (toggles, chords).
    Exact,
}

/// One action of the game: what the menu's binding section lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    /// Its key in the file (`throttle_forward`).
    pub id: &'static str,
    pub label: &'static str,
    /// The heading it lists under in the binding section.
    pub group: &'static str,
    /// What it does: the hover text.
    pub help: &'static str,
    pub kind: Kind,
    pub rule: ModRule,
}

/// One input device's bindings: where they live in the config, the inputs and modifiers it
/// has, and the defaults the game ships.
#[derive(Debug)]
pub struct Layout {
    /// The map's dotted path in the config (`controls.keymap`), for messages and for
    /// persisting one action ([`Layout::path_of`]).
    pub path: &'static str,
    /// What an input is called in messages (`key`, `pad input`).
    pub noun: &'static str,
    /// Bindings per action.
    pub slots: usize,
    /// The modifier names, in the order a binding spells them (`Shift`, `Ctrl`, `Alt`).
    pub modifiers: &'static [&'static str],
    /// Every action, in the menu's order (shared between devices, usually).
    pub actions: &'static [Action],
    /// The shipped bindings, by action id; an action not named starts unbound.
    pub defaults: &'static [(&'static str, &'static [&'static str])],
    /// The fixed actions' ids.
    pub fixed: &'static [&'static str],
    /// Is this an input name the device has (`KeyW`, `Mouse:Left`)?
    pub known: fn(&str) -> bool,
    /// How an input or modifier name reads in the menu (`KeyW` → `W`).
    pub label: fn(&str) -> String,
    /// The modifier an input's own press carries, if it is a modifier key (`ControlLeft` →
    /// `Ctrl`), so a binding to the bare modifier key resolves while it is held.
    pub carries: fn(&str) -> Option<&'static str>,
}

/// One binding: an input and the modifiers it needs (a bit per [`Layout::modifiers`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Binding {
    pub input: String,
    pub mods: u8,
}

impl Layout {
    /// Read a binding's spelling: modifiers (any order) joined by `+`, then a known input.
    /// A modifier naming the input itself is dropped (a layer button chorded with itself is
    /// just the button).
    pub fn parse(&self, text: &str) -> Option<Binding> {
        let mut parts: Vec<&str> = text.trim().split('+').collect();
        let input = parts.pop()?;
        if !(self.known)(input) {
            return None;
        }
        let mut mods = 0u8;
        for part in parts {
            let bit = self.modifiers.iter().position(|m| *m == part)?;
            if part != input {
                mods |= 1 << bit;
            }
        }
        Some(Binding {
            input: input.to_string(),
            mods,
        })
    }

    /// A binding's spelling in the file.
    pub fn spell(&self, b: &Binding) -> String {
        self.join(b, |s| s.to_string())
    }

    /// A binding as the menu shows it (`Shift+K`, `Mouse L`).
    pub fn label_of(&self, b: &Binding) -> String {
        self.join(b, self.label)
    }

    fn join(&self, b: &Binding, name: impl Fn(&str) -> String) -> String {
        let mut s = String::new();
        for (bit, m) in self.modifiers.iter().enumerate() {
            if b.mods & (1 << bit) != 0 {
                s.push_str(&name(m));
                s.push('+');
            }
        }
        s.push_str(&name(&b.input));
        s
    }

    /// The modifier bits of held modifier names.
    pub fn mods_of(&self, held: &[&str]) -> u8 {
        held.iter()
            .filter_map(|h| self.modifiers.iter().position(|m| m == h))
            .fold(0, |acc, bit| acc | 1 << bit)
    }

    /// The config path of one action's bindings (`controls.keymap.throttle_forward`), for
    /// persisting it alone.
    pub fn path_of(&self, id: &str) -> String {
        format!("{}.{id}", self.path)
    }

    pub fn action(&self, id: &str) -> Option<&'static Action> {
        self.actions.iter().find(|a| a.id == id)
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.actions.iter().position(|a| a.id == id)
    }

    pub fn is_fixed(&self, id: &str) -> bool {
        self.fixed.contains(&id)
    }

    /// The actions the menu lists for this device: every one that isn't fixed.
    pub fn listed(&self) -> impl Iterator<Item = &'static Action> + '_ {
        self.actions.iter().filter(|a| !self.is_fixed(a.id))
    }

    /// The shipped bindings of `id`.
    pub fn defaults_of(&self, id: &str) -> Vec<Binding> {
        self.defaults
            .iter()
            .filter(|(a, _)| *a == id)
            .flat_map(|(_, texts)| texts.iter().filter_map(|t| self.parse(t)))
            .take(self.slots)
            .collect()
    }

    /// The fixed action that owns `b`, if any: such a binding can't be given to another.
    pub fn fixed_owner(&self, b: &Binding) -> Option<&'static str> {
        self.fixed
            .iter()
            .copied()
            .find(|id| self.defaults_of(id).contains(b))
    }

    /// Prove the layout: action ids unique, every default and fixed id an action, every
    /// default spelling readable, no more defaults than slots, at most 8 modifiers. Every
    /// problem found, or Ok; run it from a test in the game.
    pub fn check(&self) -> Result<(), Vec<String>> {
        let mut problems = Vec::new();
        let p = self.path;
        for (i, a) in self.actions.iter().enumerate() {
            if self.actions[..i].iter().any(|b| b.id == a.id) {
                problems.push(format!("{p}: action {} listed twice", a.id));
            }
        }
        for (id, texts) in self.defaults {
            if self.action(id).is_none() {
                problems.push(format!("{p}: defaults for unknown action {id}"));
            }
            if texts.len() > self.slots {
                problems.push(format!("{p}.{id}: more defaults than {} slots", self.slots));
            }
            for t in *texts {
                if self.parse(t).is_none() {
                    problems.push(format!("{p}.{id}: unreadable default {t:?}"));
                }
            }
        }
        for id in self.fixed {
            if self.action(id).is_none() {
                problems.push(format!("{p}: unknown fixed action {id}"));
            }
        }
        if self.modifiers.len() > 8 || self.slots == 0 {
            problems.push(format!("{p}: needs 1+ slots and at most 8 modifiers"));
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems)
        }
    }
}

/// A device: names its [`Layout`], so its map can be a config field (`Bindings<Keys>`) that
/// reads and writes itself.
pub trait Device: 'static {
    const LAYOUT: &'static Layout;
}

/// A device's map: each action's bindings, packed to the front of its slots.
pub struct Bindings<D: Device> {
    /// Indexed like [`Layout::actions`].
    binds: Vec<Vec<Binding>>,
    device: PhantomData<D>,
}

impl<D: Device> Bindings<D> {
    pub fn layout(&self) -> &'static Layout {
        D::LAYOUT
    }

    /// `id`'s bindings (a fixed action's are its defaults; an unknown id has none).
    pub fn get(&self, id: &str) -> &[Binding] {
        D::LAYOUT.index(id).map_or(&[], |i| &self.binds[i])
    }

    /// The action a press of `input` with the modifiers `held` triggers: an exact binding
    /// first, else a tolerant action's bare binding. In table order.
    pub fn resolve(&self, input: &str, held: &[&str]) -> Option<&'static Action> {
        let l = D::LAYOUT;
        let mut mods = l.mods_of(held);
        let own = (l.carries)(input).into_iter().chain([input]);
        for m in own {
            if let Some(bit) = l.modifiers.iter().position(|x| *x == m) {
                mods &= !(1 << bit);
            }
        }
        let mut tolerant = None;
        for (a, binds) in l.actions.iter().zip(&self.binds) {
            for b in binds.iter().filter(|b| b.input == input) {
                if b.mods == mods {
                    return Some(a);
                }
                if tolerant.is_none() && b.mods == 0 && a.rule == ModRule::Tolerant {
                    tolerant = Some(a);
                }
            }
        }
        tolerant
    }

    /// The first press action (in table order) bound to `input` with no modifiers: what a
    /// tap of a button fires when hold actions share it (a gamepad's layer button that also
    /// opens the map).
    pub fn press_on(&self, input: &str) -> Option<&'static Action> {
        let l = D::LAYOUT;
        l.actions.iter().zip(&self.binds).find_map(|(a, binds)| {
            (a.kind == Kind::Press && binds.iter().any(|b| b.input == input && b.mods == 0))
                .then_some(a)
        })
    }

    /// Is a hold action live? Any of its bindings whose input and modifiers are all down
    /// (`down` answers input and modifier names).
    pub fn held(&self, id: &str, down: impl Fn(&str) -> bool) -> bool {
        let l = D::LAYOUT;
        self.get(id).iter().any(|b| {
            down(&b.input)
                && l.modifiers
                    .iter()
                    .enumerate()
                    .all(|(bit, m)| b.mods & (1 << bit) == 0 || down(m))
        })
    }

    /// Put `b` in `id`'s slot `slot`, replacing what was there (an empty slot past the last
    /// binding takes it next in line: bindings stay packed). A binding belongs to one action, so it is taken off
    /// whichever action had it; that action is returned (for a notice: "W was Accelerate").
    /// Fails for a fixed action, a fixed action's binding, or an unknown id.
    pub fn assign(
        &mut self,
        id: &str,
        slot: usize,
        b: Binding,
    ) -> Result<Option<&'static Action>, String> {
        let l = D::LAYOUT;
        let i = l.index(id).ok_or_else(|| format!("no action {id}"))?;
        if l.is_fixed(id) {
            return Err(format!("{id} is fixed"));
        }
        if let Some(owner) = l.fixed_owner(&b) {
            return Err(format!("{} is fixed to {owner}", l.label_of(&b)));
        }
        let mut moved = None;
        for (j, binds) in self.binds.iter_mut().enumerate() {
            let before = binds.len();
            binds.retain(|x| *x != b);
            if j != i && binds.len() != before {
                moved = Some(&l.actions[j]);
            }
        }
        let binds = &mut self.binds[i];
        match binds.get_mut(slot.min(l.slots - 1)) {
            Some(old) => *old = b,
            None => binds.push(b),
        }
        Ok(moved)
    }

    /// Empty `id`'s slot `slot` (the rest move up).
    pub fn clear(&mut self, id: &str, slot: usize) {
        if let Some(i) = D::LAYOUT.index(id).filter(|_| !D::LAYOUT.is_fixed(id))
            && slot < self.binds[i].len()
        {
            self.binds[i].remove(slot);
        }
    }

    /// `id`'s bindings as the menu shows them, one per slot (`None` = empty).
    pub fn labels(&self, id: &str) -> Vec<Option<String>> {
        let l = D::LAYOUT;
        let binds = self.get(id);
        (0..l.slots)
            .map(|s| binds.get(s).map(|b| l.label_of(b)))
            .collect()
    }
}

impl<D: Device> Default for Bindings<D> {
    fn default() -> Self {
        Bindings {
            binds: D::LAYOUT
                .actions
                .iter()
                .map(|a| D::LAYOUT.defaults_of(a.id))
                .collect(),
            device: PhantomData,
        }
    }
}

impl<D: Device> Clone for Bindings<D> {
    fn clone(&self) -> Self {
        Bindings {
            binds: self.binds.clone(),
            device: PhantomData,
        }
    }
}

impl<D: Device> PartialEq for Bindings<D> {
    fn eq(&self, other: &Self) -> bool {
        self.binds == other.binds
    }
}

impl<D: Device> std::fmt::Debug for Bindings<D> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let l = D::LAYOUT;
        f.debug_map()
            .entries(
                l.actions
                    .iter()
                    .zip(&self.binds)
                    .map(|(a, b)| (a.id, b.iter().map(|b| l.spell(b)).collect::<Vec<_>>())),
            )
            .finish()
    }
}

/// `{ "<action id>": ["<binding>", …] }` for every listed action, sorted by id.
impl<D: Device> Serialize for Bindings<D> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let l = D::LAYOUT;
        let m: BTreeMap<&str, Vec<String>> = l
            .actions
            .iter()
            .zip(&self.binds)
            .filter(|(a, _)| !l.is_fixed(a.id))
            .map(|(a, b)| (a.id, b.iter().map(|b| l.spell(b)).collect()))
            .collect();
        m.serialize(s)
    }
}

/// Read leniently: the defaults, with each action the file names replaced. Unknown actions,
/// fixed ones, unreadable bindings and fixed bindings are skipped, with a note.
impl<'de, D: Device> Deserialize<'de> for Bindings<D> {
    fn deserialize<De: Deserializer<'de>>(d: De) -> Result<Self, De::Error> {
        let l = D::LAYOUT;
        let p = l.path;
        let m: BTreeMap<String, Vec<String>> = BTreeMap::deserialize(d)?;
        let mut out = Bindings::<D>::default();
        for (id, texts) in m {
            let Some(i) = l.index(&id) else {
                eprintln!("note: config: {p}: unknown action {id:?} ignored");
                continue;
            };
            if l.is_fixed(&id) {
                continue;
            }
            let mut binds = Vec::new();
            for t in texts.iter().take(l.slots) {
                match l.parse(t) {
                    Some(b) if l.fixed_owner(&b).is_some() => {
                        eprintln!("note: config: {p}.{id}: {t:?} is a fixed {}", l.noun)
                    }
                    Some(b) => binds.push(b),
                    None => eprintln!("note: config: {p}.{id}: unreadable {} {t:?}", l.noun),
                }
            }
            // A list that named bindings, none of them usable, is a mistake in the file,
            // not a wish to unbind (that is `[]`): the action keeps its defaults.
            if binds.is_empty() && !texts.is_empty() {
                eprintln!("note: config: {p}.{id}: nothing usable, keeping the defaults");
                continue;
            }
            out.binds[i] = binds;
        }
        Ok(out)
    }
}
