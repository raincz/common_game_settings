//! The bindings' contract, on the shared fixture (`common`): spellings, resolution with
//! modifiers, one owner per binding, fixed actions, the file shape and its lenient reading.

mod common;

use common::*;
use common_game_settings::bindings::{Bindings, Layout};
use common_game_settings::layered::ConfigFile;
use serde_json::json;

fn id(a: Option<&common_game_settings::bindings::Action>) -> Option<&'static str> {
    a.map(|a| a.id)
}

#[test]
fn the_layouts_check_out() {
    assert_eq!(KEYS.check(), Ok(()));
    assert_eq!(PADS.check(), Ok(()));
    const BAD: Layout = Layout {
        path: "bad",
        defaults: &[
            ("forward", &["KeyW", "ArrowUp", "KeyQ"]),
            ("fly", &["KeyW"]),
            ("map", &["Hyper+Enter"]),
        ],
        fixed: &["nothing"],
        ..KEYS
    };
    let problems = BAD.check().unwrap_err().join("\n");
    for want in [
        "bad.forward: more defaults than 2 slots",
        "bad: defaults for unknown action fly",
        "bad.map: unreadable default \"Hyper+Enter\"",
        "bad: unknown fixed action nothing",
    ] {
        assert!(problems.contains(want), "{want} in:\n{problems}");
    }
}

#[test]
fn spellings_read_write_and_label() {
    let b = KEYS.parse("Ctrl+Shift+KeyL").unwrap();
    assert_eq!(
        KEYS.spell(&b),
        "Shift+Ctrl+KeyL",
        "modifiers in the layout's order"
    );
    assert_eq!(KEYS.label_of(&b), "Shift+Ctrl+L");
    assert_eq!(KEYS.label_of(&KEYS.parse("Mouse:Left").unwrap()), "Mouse L");
    assert_eq!(KEYS.parse("Hyper+KeyL"), None, "an unknown modifier");
    assert_eq!(KEYS.parse("KeyZ"), None, "an input the device lacks");
    let pad = PADS.parse("View+View").unwrap();
    assert_eq!(
        PADS.spell(&pad),
        "View",
        "the layer chorded with itself is the button"
    );
}

#[test]
fn the_file_shape() {
    let cfg = Config::default();
    let v = serde_json::to_value(&cfg).unwrap();
    assert_eq!(
        v["keymap"],
        json!({
            "demolish": ["Shift+KeyL"],
            "forward": ["KeyW", "ArrowUp"],
            "map": ["Enter"],
            "selector": ["ControlLeft", "ControlRight"],
        }),
        "sorted by id, fixed actions left out"
    );
    assert_eq!(
        v["padmap"],
        json!({"demolish": ["View+North"], "forward": ["South"], "map": ["View"], "selector": []}),
        "an unbound action is an empty list"
    );
    let back: Config = serde_json::from_value(v).unwrap();
    assert_eq!(back.keymap, cfg.keymap);
    assert_eq!(back.padmap, cfg.padmap);
}

#[test]
fn reading_is_lenient() {
    let cfg: Config = serde_json::from_value(json!({
        "keymap": {
            "forward": ["KeyQ", "Gibberish", "ArrowUp"],
            "teleport": ["KeyT"],
            "sky": ["KeyQ"],
            "map": ["F6"],
            "selector": [],
        },
        "padmap": {"forward": ["Gibberish"], "demolish": []},
    }))
    .unwrap();
    let k = &cfg.keymap;
    let spelled = |id| k.get(id).iter().map(|b| KEYS.spell(b)).collect::<Vec<_>>();
    // Up to two slots read; the unreadable one is skipped, not the rest.
    assert_eq!(spelled("forward"), ["KeyQ"]);
    assert_eq!(
        spelled("map"),
        ["Enter"],
        "F6 is the fixed sky's: nothing usable, so the defaults"
    );
    assert!(k.get("selector").is_empty(), "an explicit [] unbinds");
    let p = &cfg.padmap;
    let pad = |id| p.get(id).iter().map(|b| PADS.spell(b)).collect::<Vec<_>>();
    assert_eq!(
        pad("forward"),
        ["South"],
        "an unreadable pad input keeps the default"
    );
    assert!(p.get("demolish").is_empty());
    assert_eq!(
        spelled("sky"),
        ["F6"],
        "a fixed action keeps its key whatever the file says"
    );
    assert_eq!(
        spelled("demolish"),
        ["Shift+KeyL"],
        "not named: the default"
    );
}

#[test]
fn a_press_resolves_exact_first_then_tolerant() {
    let k = Bindings::<Keys>::default();
    assert_eq!(id(k.resolve("KeyW", &[])), Some("forward"));
    assert_eq!(
        id(k.resolve("KeyW", &["Shift"])),
        Some("forward"),
        "flying with Shift held"
    );
    assert_eq!(id(k.resolve("KeyL", &["Shift"])), Some("demolish"));
    assert_eq!(
        id(k.resolve("KeyL", &[])),
        None,
        "an exact chord needs its modifier"
    );
    assert_eq!(
        id(k.resolve("ControlLeft", &["Ctrl"])),
        Some("selector"),
        "a modifier key's own press carries its modifier"
    );
    assert_eq!(
        id(k.resolve("F6", &[])),
        Some("sky"),
        "fixed actions resolve too"
    );
    let p = Bindings::<Pads>::default();
    assert_eq!(id(p.resolve("North", &["View"])), Some("demolish"));
    assert_eq!(id(p.resolve("North", &[])), None);
    assert_eq!(
        id(p.resolve("View", &["View"])),
        Some("map"),
        "the layer's own press"
    );
    assert_eq!(
        id(p.resolve("South", &["View"])),
        Some("forward"),
        "tolerant under the layer"
    );

    // A tap of the layer button: the press action on it, not the hold sharing it.
    assert_eq!(id(p.press_on("View")), Some("map"));
    assert_eq!(id(p.press_on("North")), None, "demolish needs the layer");
    assert_eq!(id(k.press_on("KeyW")), None, "forward is a hold");

    let down = |names: &'static [&'static str]| move |n: &str| names.contains(&n);
    assert!(k.held("forward", down(&["ArrowUp"])));
    assert!(!k.held("forward", down(&["KeyL"])));
    assert!(p.held("demolish", down(&["North", "View"])));
    assert!(
        !p.held("demolish", down(&["North"])),
        "a layered hold needs the layer down"
    );
}

#[test]
fn a_binding_has_one_owner() {
    let mut k = Bindings::<Keys>::default();
    let key = |t| KEYS.parse(t).unwrap();
    let labels = |k: &Bindings<Keys>, id| k.labels(id);
    let s = |t: &str| Some(t.to_string());
    // Into an empty slot: next in line. W leaves Accelerate (packed to the front).
    let moved = k.assign("map", 1, key("KeyW")).unwrap();
    assert_eq!(
        id(moved),
        Some("forward"),
        "for the notice: W was Accelerate"
    );
    assert_eq!(labels(&k, "forward"), [s("Up"), None]);
    assert_eq!(labels(&k, "map"), [s("Enter"), s("W")]);
    // Into a taken slot: it replaces what was there.
    assert_eq!(
        k.assign("map", 1, key("Shift+KeyL")).unwrap().map(|a| a.id),
        Some("demolish")
    );
    assert_eq!(labels(&k, "map"), [s("Enter"), s("Shift+L")]);
    assert!(k.get("demolish").is_empty());
    // The same binding in the action's own other slot moves rather than doubling.
    assert_eq!(k.assign("map", 0, key("Shift+KeyL")).unwrap(), None);
    assert_eq!(labels(&k, "map"), [s("Shift+L"), None]);
    // Fixed actions and their keys are refused.
    assert_eq!(
        k.assign("map", 0, key("F6")).unwrap_err(),
        "F6 is fixed to sky"
    );
    assert_eq!(k.assign("sky", 0, key("KeyQ")).unwrap_err(), "sky is fixed");
    assert_eq!(
        k.assign("teleport", 0, key("KeyQ")).unwrap_err(),
        "no action teleport"
    );
    // Clearing moves the rest up.
    k.assign("map", 1, key("Enter")).unwrap();
    k.clear("map", 0);
    assert_eq!(labels(&k, "map"), [s("Enter"), None]);
}

#[test]
fn a_rebind_persists_that_action_alone() {
    let dir = std::env::temp_dir().join(format!("cgs-bind-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = ConfigFile {
        path: dir.join("game.json"),
        version: 1,
        readme: "test".into(),
        app: "game".into(),
    };
    let mut cfg: Config = file.load(false).unwrap();
    cfg.keymap
        .assign("forward", 0, KEYS.parse("KeyQ").unwrap())
        .unwrap();
    file.persist(&cfg, &KEYS.path_of("forward")).unwrap();
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file.path).unwrap()).unwrap();
    assert_eq!(written, json!({"keymap": {"forward": ["KeyQ", "ArrowUp"]}}));
    // Reset: unset the whole map, and the defaults are back.
    file.unset(KEYS.path).unwrap();
    let cfg: Config = file.load(false).unwrap();
    assert_eq!(cfg.keymap, Bindings::<Keys>::default());
    std::fs::remove_dir_all(&dir).unwrap();
}
