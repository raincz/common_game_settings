//! The two-layer config's contract: absent options follow the code's default, set ones stay
//! set, the player's file is touched one key at a time, a stale baseline regenerates.

use common_game_settings::layered::ConfigFile;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Config {
    render: Render,
    audio: Audio,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Render {
    smooth: bool,
    fog: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Audio {
    volume: f32,
}

impl Default for Render {
    fn default() -> Self {
        Render {
            smooth: false,
            fog: 20,
        }
    }
}

impl Default for Audio {
    fn default() -> Self {
        Audio { volume: 0.5 }
    }
}

/// A fresh folder for one test.
fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cgs-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn file(d: &std::path::Path, version: u64) -> ConfigFile {
    ConfigFile {
        path: d.join("game.json"),
        version,
        readme: "The defaults. Put your overrides in game.json.".into(),
        app: "game".into(),
    }
}

fn read(p: &std::path::Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

#[test]
fn no_files_gives_the_defaults_and_writes_the_baseline() {
    let d = dir("fresh");
    let f = file(&d, 1);
    let c: Config = f.load(false).unwrap();
    assert_eq!(c, Config::default());
    let base = read(&f.defaults_path());
    assert_eq!(base["_version"], 1);
    assert_eq!(base["render"]["fog"], 20);
    assert!(
        !f.path.exists(),
        "the player's file isn't created by loading"
    );
}

#[test]
fn the_players_file_is_sparse_and_wins() {
    let d = dir("sparse");
    let f = file(&d, 1);
    std::fs::write(&f.path, r#"{ "render": { "fog": 50 } }"#).unwrap();
    let c: Config = f.load(false).unwrap();
    assert_eq!(c.render.fog, 50);
    assert!(!c.render.smooth, "untouched options keep their defaults");
    assert_eq!(c.audio.volume, 0.5);
}

/// Persisting touches only its key; it writes the value even when it equals the default;
/// hand-written and unknown keys survive.
#[test]
fn persist_writes_one_key_and_keeps_the_rest() {
    let d = dir("persist");
    let f = file(&d, 1);
    std::fs::write(
        &f.path,
        r#"{ "render": { "fog": 50 }, "future": { "thing": 3 } }"#,
    )
    .unwrap();
    let mut c: Config = f.load(false).unwrap();
    c.audio.volume = 0.5; // the default, chosen in the menu
    f.persist(&c, "audio.volume").unwrap();
    let v = read(&f.path);
    assert_eq!(v["audio"]["volume"], 0.5, "set to the default is still set");
    assert_eq!(v["render"]["fog"], 50);
    assert_eq!(v["future"]["thing"], 3, "unknown keys survive");
    assert!(
        v["render"].get("smooth").is_none(),
        "nothing else is filled in"
    );
}

/// A new version changes a default: the absent option follows it, the set one doesn't.
#[test]
fn absent_options_follow_new_defaults_set_ones_stay() {
    let d = dir("evolve");
    let f = file(&d, 1);
    std::fs::write(&f.path, r#"{ "render": { "fog": 20 } }"#).unwrap();
    let _: Config = f.load(false).unwrap();
    // the next version: smooth on and fog 40 by default (a schema bump)
    let mut base = read(&f.defaults_path());
    base["render"]["smooth"] = true.into();
    base["render"]["fog"] = 40.into();
    base["_version"] = 1.into();
    std::fs::write(f.defaults_path(), base.to_string()).unwrap();
    let c: Config = f.load(false).unwrap();
    assert!(c.render.smooth, "absent: the new default");
    assert_eq!(c.render.fog, 20, "set (to the old default): stays");
}

#[test]
fn a_stale_baseline_regenerates() {
    let d = dir("stale");
    let old = file(&d, 1);
    let _: Config = old.load(false).unwrap();
    std::fs::write(
        old.defaults_path(),
        r#"{ "_version": 1, "render": { "fog": 99 } }"#,
    )
    .unwrap();
    let new = file(&d, 2);
    let c: Config = new.load(false).unwrap();
    assert_eq!(c.render.fog, 20, "the stale baseline's value is gone");
    assert_eq!(read(&new.defaults_path())["_version"], 2);
}

#[test]
fn unset_returns_an_option_to_the_default() {
    let d = dir("unset");
    let f = file(&d, 1);
    std::fs::write(&f.path, r#"{ "render": { "fog": 50, "smooth": true } }"#).unwrap();
    f.unset("render.fog").unwrap();
    let c: Config = f.load(false).unwrap();
    assert_eq!(c.render.fog, 20);
    assert!(c.render.smooth);
}

#[test]
fn malformed_or_missing_explicit_files_are_errors() {
    let d = dir("errors");
    let f = file(&d, 1);
    assert!(f.load::<Config>(true).is_err(), "a named file must exist");
    std::fs::write(&f.path, "{ not json").unwrap();
    assert!(f.load::<Config>(false).is_err(), "malformed is loud");
}
