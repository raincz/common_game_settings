//! The config file in two layers.
//!
//! - **`<name>.json.defaults`**: the baseline, every option spelled out with its default.
//!   Generated from the game's `Config::default()` when missing and regenerated when its
//!   `_version` stamp differs from the game's, so it doubles as the always-current option
//!   reference. Generated output: not for editing (overwritten on the next schema bump).
//! - **`<name>.json`**: optional and sparse, the same structure, only what the player set.
//!   The options menu writes one option at a time into it ([`ConfigFile::persist`]); a player
//!   may also edit it by hand. Deleting a key returns the option to the default.
//!
//! Loading deep-merges the player's file over the baseline and deserializes the result.
//! Unknown keys are ignored, so an older binary tolerates a newer file and the reverse.
//! Malformed JSON is an error: better loud than silently default.
//!
//! **Absent or set.** An option the player never touched is absent from `<name>.json` and
//! follows the code's default as it changes from version to version. One the player set is
//! present with its value, even when that value equals today's default: choosing the default
//! in a menu is still a choice. So the file stays small, and advanced or debugging options
//! never appear in it unless someone set them.
//!
//! **Bump the version** whenever an option is added, renamed, retyped or its default
//! changes; a stale baseline would otherwise be merged under the player's file with old
//! values or shapes.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// A game's config file: its path, its schema stamp, and the note written into the baseline.
#[derive(Debug, Clone)]
pub struct ConfigFile {
    /// The player's file (`<name>.json`); the baseline is beside it as `<name>.json.defaults`.
    pub path: PathBuf,
    /// The baseline's schema stamp (`_version`).
    pub version: u64,
    /// The `_readme` text of the baseline: what the file is and where overrides go.
    pub readme: String,
    /// The game's name, for the messages (`"… is from an older <app> — regenerating"`).
    pub app: String,
}

impl ConfigFile {
    /// The baseline's path: `<path>.defaults`.
    pub fn defaults_path(&self) -> PathBuf {
        let mut os = self.path.as_os_str().to_owned();
        os.push(".defaults");
        PathBuf::from(os)
    }

    /// Load the two layers into the game's config. `explicit`: the player named this path
    /// (`--config`), so it must exist; otherwise a missing file is simply no overrides.
    pub fn load<C: Serialize + DeserializeOwned + Default>(
        &self,
        explicit: bool,
    ) -> Result<C, String> {
        let defaults_path = self.defaults_path();
        self.ensure_defaults::<C>()?;
        let mut merged = match std::fs::read_to_string(&defaults_path) {
            Ok(text) => serde_json::from_str::<Value>(&text)
                .map_err(|e| format!("{}: {e}", defaults_path.display()))?,
            Err(_) => Value::Object(Default::default()),
        };
        match std::fs::read_to_string(&self.path) {
            Ok(text) => {
                let overlay = serde_json::from_str::<Value>(&text)
                    .map_err(|e| format!("{}: {e}", self.path.display()))?;
                merge(&mut merged, overlay);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !explicit => {}
            Err(e) => return Err(format!("{}: {e}", self.path.display())),
        }
        serde_json::from_value(merged).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    /// Write the baseline when it is missing or its stamp isn't [`Self::version`].
    pub fn ensure_defaults<C: Serialize + Default>(&self) -> Result<(), String> {
        let path = self.defaults_path();
        if let Ok(text) = std::fs::read_to_string(&path) {
            let current = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v.get("_version").and_then(Value::as_u64));
            if current == Some(self.version) {
                return Ok(());
            }
            println!(
                "config: {} is from an older {} — regenerating (overrides in {} are untouched)",
                path.display(),
                self.app,
                self.path.display()
            );
        }
        write_atomic(&path, &(self.baseline::<C>() + "\n"))?;
        println!("config: wrote defaults baseline {}", path.display());
        Ok(())
    }

    /// The baseline's text: `C::default()` with `_readme` and `_version`.
    pub fn baseline<C: Serialize + Default>(&self) -> String {
        let mut v = serde_json::to_value(C::default()).expect("config serializes");
        if let Value::Object(o) = &mut v {
            o.insert("_readme".into(), Value::String(self.readme.clone()));
            o.insert("_version".into(), serde_json::json!(self.version));
        }
        serde_json::to_string_pretty(&v).expect("config serializes")
    }

    /// Write one option's current value from `cfg` into the player's file, at its dotted
    /// `path` (`"render.enhancement.smooth_shading"`). Only that key is touched: every other
    /// key, hand-written ones and unknown ones included, stays as it was. The value is
    /// written even when it equals the default (absent or set).
    pub fn persist<C: Serialize>(&self, cfg: &C, path: &str) -> Result<(), String> {
        let full = serde_json::to_value(cfg).map_err(|e| e.to_string())?;
        let mut leaf = &full;
        for seg in path.split('.') {
            leaf = leaf
                .get(seg)
                .ok_or_else(|| format!("no option {path} in the config"))?;
        }
        let leaf = leaf.clone();
        let mut root = std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .unwrap_or_else(|| serde_json::json!({}));
        set_path(&mut root, path, leaf);
        let text = serde_json::to_string_pretty(&root).expect("json serializes") + "\n";
        write_atomic(&self.path, &text)
    }

    /// Remove the option at dotted `path` from the player's file, so it follows the default
    /// again (a "reset" action; empty parent objects are left as they are).
    pub fn unset(&self, path: &str) -> Result<(), String> {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return Ok(());
        };
        let mut root: Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", self.path.display()))?;
        let segs: Vec<&str> = path.split('.').collect();
        let mut slot = &mut root;
        for seg in &segs[..segs.len() - 1] {
            match slot.get_mut(*seg) {
                Some(v) => slot = v,
                None => return Ok(()),
            }
        }
        if let Some(o) = slot.as_object_mut() {
            o.remove(*segs.last().expect("a path"));
        }
        let text = serde_json::to_string_pretty(&root).expect("json serializes") + "\n";
        write_atomic(&self.path, &text)
    }
}

/// Deep-merge `overlay` into `base`: objects merge key by key, anything else is replaced by
/// the overlay's value.
pub fn merge(base: &mut Value, overlay: Value) {
    match (base, overlay) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(slot) => merge(slot, v),
                    None => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (b, o) => *b = o,
    }
}

/// Set dotted `path` in `root` to `value`, making the objects on the way (a non-object in
/// the way is replaced by one).
fn set_path(root: &mut Value, path: &str, value: Value) {
    let segs: Vec<&str> = path.split('.').collect();
    let mut slot = root;
    for seg in &segs[..segs.len() - 1] {
        if !slot.get(*seg).is_some_and(Value::is_object) {
            slot[*seg] = serde_json::json!({});
        }
        slot = &mut slot[*seg];
    }
    slot[*segs.last().expect("a path")] = value;
}

/// Write `text` to `path` through a temporary file beside it and a rename, so a crash
/// mid-write leaves the old file. The folder is made if needed (a fresh config folder).
pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text)
        .and_then(|_| std::fs::rename(&tmp, path))
        .map_err(|e| format!("{}: {e}", path.display()))
}
