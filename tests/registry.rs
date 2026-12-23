//! The registry's contract, on the shared fixture (`common`).

mod common;

use common::*;
use common_game_settings::registry::{
    Choice, Fidelity, Lit, Registry, Spec, Stop, Widget, edit, get, snapshot,
};
use serde_json::{Value, json};

#[test]
fn the_table_checks_out_against_the_config() {
    assert_eq!(REGISTRY.check::<Config>(INTERNAL), Ok(()));
}

#[test]
fn the_check_finds_what_drifted() {
    let problems = |specs: &'static [Spec], internal: &[&str]| {
        Registry {
            specs,
            advanced: &["render · debug"],
        }
        .check::<Config>(internal)
        .unwrap_err()
        .join("\n")
    };
    // An empty table: every option is unlisted, and an advanced group has no rows.
    let all = problems(&[], &[]);
    for want in [
        "render.sky: an option in the config, not in the table",
        "keys",
        "gamedata: an option",
        "advanced group \"render · debug\" has no options",
    ] {
        assert!(all.contains(want), "{want} in:\n{all}");
    }
    // A wrong path, a value its type can't take, an alias that reads back renamed, a
    // default that isn't a selection, a listed-twice row.
    const BAD: &[Spec] = &[
        Spec {
            path: "render.skye",
            ..Spec::NEW
        },
        Spec {
            path: "render.fog",
            widget: Widget::Stops(&[Stop {
                value: Lit::Float(20.5),
                label: "x",
            }]),
            faithful: Lit::Int(20),
            ..Spec::NEW
        },
        Spec {
            path: "gameplay.jar_snap",
            widget: Widget::Toggle {
                values: [Lit::Str("off"), Lit::Str("on")],
                help: ["", ""],
            },
            faithful: Lit::Str("retail"),
            ..Spec::NEW
        },
        Spec {
            path: "gameplay.thrust",
            widget: Widget::Choice(&[Choice {
                value: Lit::Str("classic"),
                label: "",
                help: "",
            }]),
            faithful: Lit::Str("classic"),
            ..Spec::NEW
        },
        Spec {
            path: "render.sky",
            faithful: Lit::Bool(true),
            ..Spec::NEW
        },
        Spec {
            path: "render.sky",
            faithful: Lit::Bool(true),
            ..Spec::NEW
        },
    ];
    let bad = problems(BAD, INTERNAL);
    for want in [
        "render.skye: not in the config",
        "render.fog: render.fog = 20.5",
        "gameplay.jar_snap: gameplay.jar_snap = \"off\" reads back as \"retail\"",
        "gameplay.thrust: the default enhanced is none of its selections",
        "render.sky: listed twice",
    ] {
        assert!(bad.contains(want), "{want} in:\n{bad}");
    }
}

#[test]
fn a_stock_run_rolls_up_from_the_classes() {
    let stock = Config::default();
    let r = REGISTRY.rollup(&snapshot(&stock));
    // Crosshair, thrust: enhancements on by default. Sky is a preference; the slider sits
    // on its original value.
    assert_eq!(
        (r.verdict, r.enhancements, r.modifiers, r.patches),
        (Fidelity::Enhanced, 2, 0, 0)
    );

    let mut classic = snapshot(&stock);
    spec("render.preset").set_index(&mut classic, 1).unwrap();
    spec("gameplay.jar_snap")
        .set_index(&mut classic, 1)
        .unwrap();
    let r = REGISTRY.rollup(&classic);
    assert_eq!(
        (r.verdict, r.patches),
        (Fidelity::Faithful, 1),
        "a patch never flips it"
    );

    // Any value in an override counts, even the game's own default number.
    set(&mut classic, "gameplay.pool", json!(1000));
    assert_eq!(REGISTRY.rollup(&classic).verdict, Fidelity::Modified);
}

fn set(cfg: &mut Value, path: &str, v: Value) {
    common_game_settings::registry::set_existing(cfg, path, v).unwrap();
}

#[test]
fn values_read_as_the_menu_shows_them() {
    let mut cfg = snapshot(&Config::default());
    let text = |cfg: &Value, path| spec(path).text(cfg);
    assert_eq!(text(&cfg, "render.sky"), "on");
    assert_eq!(text(&cfg, "gameplay.thrust"), "enhanced");
    assert_eq!(text(&cfg, "gameplay.jar_snap"), "off");
    assert_eq!(
        text(&cfg, "render.fog"),
        "20 tiles",
        "the game's own formatting"
    );
    assert_eq!(text(&cfg, "render.marker_scale"), "1.0");
    assert_eq!(text(&cfg, "gameplay.pool"), "unset");
    assert_eq!(text(&cfg, "render.preset"), "enhanced");
    set(&mut cfg, "render.crosshair", json!(false));
    assert_eq!(text(&cfg, "render.preset"), "custom", "a hand-tuned member");
    assert_eq!(spec("render.preset").index(&cfg), Some(2));
    // A legacy alias in the player's file reads as its arm once loaded.
    let loaded: Config = serde_json::from_value(json!({"gameplay": {"jar_snap": "on"}})).unwrap();
    assert_eq!(text(&snapshot(&loaded), "gameplay.jar_snap"), "on");
    // Stops between stops read as the nearest; an exact stop shows its own formatting.
    set(&mut cfg, "render.fog", json!(33));
    assert_eq!(spec("render.fog").index(&cfg), Some(2));
}

#[test]
fn stepping_moves_one_notch() {
    let mut cfg = snapshot(&Config::default());
    let step = |cfg: &mut Value, path, fwd| spec(path).step(cfg, fwd);
    // Toggle flips both ways, enum-valued too.
    assert!(step(&mut cfg, "gameplay.jar_snap", true));
    assert_eq!(get(&cfg, "gameplay.jar_snap"), Some(&json!("patched")));
    assert!(step(&mut cfg, "gameplay.jar_snap", true));
    assert_eq!(get(&cfg, "gameplay.jar_snap"), Some(&json!("retail")));
    // A choice cycles round.
    assert!(step(&mut cfg, "gameplay.thrust", true));
    assert_eq!(get(&cfg, "gameplay.thrust"), Some(&json!("classic")));
    // Stops stop at the ends, and stay whole numbers.
    assert!(step(&mut cfg, "render.fog", true));
    assert_eq!(get(&cfg, "render.fog"), Some(&json!(40)));
    assert!(!step(&mut cfg, "render.fog", true));
    // A slider moves a step and clamps.
    for _ in 0..20 {
        step(&mut cfg, "render.marker_scale", true);
    }
    assert_eq!(get(&cfg, "render.marker_scale"), Some(&json!(3.0)));
    assert!(!step(&mut cfg, "render.marker_scale", true));
    // Presets cycle through the presets only; from custom, forward lands on the first.
    set(&mut cfg, "render.crosshair", json!(false));
    set(&mut cfg, "gameplay.thrust", json!("enhanced"));
    assert_eq!(spec("render.preset").text(&cfg), "custom");
    assert!(step(&mut cfg, "render.preset", true));
    assert_eq!(spec("render.preset").text(&cfg), "enhanced");
    assert!(step(&mut cfg, "render.preset", true));
    assert_eq!(spec("render.preset").text(&cfg), "classic");
    assert!(step(&mut cfg, "render.preset", true));
    assert_eq!(spec("render.preset").text(&cfg), "enhanced");
    // Read-only never moves; "custom" can't be chosen.
    assert!(!step(&mut cfg, "gameplay.pool", true));
    assert!(spec("render.preset").set_index(&mut cfg, 2).is_err());
}

#[test]
fn edits_reach_the_typed_config_or_leave_it_alone() {
    let mut cfg = Config::default();
    let s = spec("render.marker_scale");
    edit(&mut cfg, |v| s.set_number(v, 1.6)).unwrap();
    assert_eq!(cfg.render.marker_scale, 1.5, "snapped to the step");
    let changed = edit(&mut cfg, |v| Ok(spec("render.preset").step(v, true))).unwrap();
    assert!(changed);
    assert_eq!(
        (cfg.render.crosshair, cfg.gameplay.thrust),
        (false, Model::Classic)
    );
    // A value the type can't take is refused, and the config is unchanged.
    let err = edit(&mut cfg, |v| {
        common_game_settings::registry::set_existing(v, "render.fog", json!("far"))
    });
    assert!(err.is_err());
    assert_eq!(cfg.render.fog, 20);
}

#[test]
fn what_a_menu_change_writes() {
    assert_eq!(spec("render.sky").written_paths(), ["render.sky"]);
    assert_eq!(
        spec("render.preset").written_paths(),
        ["render.crosshair", "gameplay.thrust"],
        "a preset row writes its options, never itself"
    );
    assert!(
        spec("gameplay.god_mode").written_paths().is_empty(),
        "doesn't persist"
    );
    assert!(REGISTRY.is_advanced(spec("gameplay.god_mode")));
    assert!(!REGISTRY.is_advanced(spec("render.sky")));
}
