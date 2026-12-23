//! The menu model's contract, on the shared fixture (`common`): which rows a tab shows,
//! which are live, the help texts, gamepad navigation and slider drags.

mod common;

use common::*;
use common_game_settings::menu::{
    Cursor, Focus, Nav, NavOut, Row, View, changed, faithful_index, selection_help, slide,
    track_position,
};
use common_game_settings::registry::{get, snapshot};
use serde_json::json;

/// A row list as short strings: `#HEADING`, `option path`, `@action`, `reset`.
fn names(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .map(|r| match r {
            Row::Heading { text, advanced } => {
                format!("#{text}{}", if *advanced { " (adv)" } else { "" })
            }
            Row::Option(s) => s.path.to_string(),
            Row::Action(a) => format!("@{}", a.id),
            Row::Reset => "reset".into(),
        })
        .collect()
}

#[test]
fn a_tab_lists_its_groups() {
    let plain = View::new(false, true);
    assert_eq!(
        names(&MENU.rows(0, &plain)),
        [
            "#PRESET",
            "render.preset",
            "#PREFERENCE",
            "render.sky",
            "render.fog",
            "#ENHANCEMENT",
            "render.crosshair",
            "render.marker_scale"
        ]
    );
    // The binding section after the controls group; the fixed action isn't listed; the
    // advanced groups only with the switch on.
    let gameplay = [
        "#CONTROLS",
        "gameplay.thrust",
        "#KEYS: FLIGHT",
        "@forward",
        "#KEYS: SPELLS",
        "@selector",
        "@demolish",
        "#KEYS: SCREENS",
        "@map",
        "reset",
    ];
    assert_eq!(names(&MENU.rows(1, &plain)), gameplay);
    let advanced = View::new(true, true);
    let rows = names(&MENU.rows(1, &advanced));
    assert_eq!(rows[..gameplay.len()], gameplay);
    assert_eq!(
        rows[gameplay.len()..],
        [
            "#PATCHES (adv)",
            "gameplay.jar_snap",
            "#CHEAT (adv)",
            "gameplay.god_mode",
            "gameplay.pool"
        ]
    );
    // The game hides a row of its own.
    let hide_sky = |s: &common_game_settings::registry::Spec| s.path == "render.sky";
    let view = View {
        hidden: &hide_sky,
        ..View::new(false, true)
    };
    assert!(!names(&MENU.rows(0, &view)).contains(&"render.sky".to_string()));
    assert!(MENU.rows(9, &plain).is_empty(), "no such tab");
}

#[test]
fn which_rows_are_live() {
    let playing = View::new(true, true);
    let launcher = View::new(true, false);
    assert!(MENU.live(spec("render.sky"), &playing));
    assert!(!MENU.live(spec("gameplay.pool"), &launcher), "read-only");
    assert!(
        !MENU.live(spec("gameplay.thrust"), &playing),
        "startup, during play"
    );
    assert!(MENU.live(spec("gameplay.thrust"), &launcher));
    let host_rules = |path: &str| path == "render.crosshair";
    let session = View {
        pinned: &host_rules,
        ..View::new(true, false)
    };
    assert!(!MENU.live(spec("render.crosshair"), &session));
    assert!(
        !MENU.live(spec("render.preset"), &session),
        "it would set a pinned option"
    );
    assert!(MENU.live(spec("render.sky"), &session));
}

#[test]
fn changed_and_help() {
    // The original's selection, for a menu that marks it (`OFF (RETAIL)`).
    assert_eq!(faithful_index(spec("render.sky")), Some(1), "on");
    assert_eq!(faithful_index(spec("render.crosshair")), Some(0), "off");
    assert_eq!(faithful_index(spec("gameplay.jar_snap")), Some(0), "retail");
    assert_eq!(faithful_index(spec("gameplay.thrust")), Some(0), "classic");
    assert_eq!(faithful_index(spec("render.fog")), Some(1), "20 tiles");
    assert_eq!(faithful_index(spec("render.preset")), Some(1), "classic");
    assert_eq!(
        faithful_index(spec("render.marker_scale")),
        None,
        "a slider"
    );
    // labels() names the selections in index order, toggles included, so a menu can put
    // labels()[index] and the mark side by side.
    let cfg = snapshot(&Config::default());
    for path in [
        "render.sky",
        "render.crosshair",
        "gameplay.jar_snap",
        "gameplay.thrust",
    ] {
        let s = spec(path);
        let i = s.index(&cfg).unwrap();
        assert_eq!(s.labels()[i], s.text(&cfg), "{path}");
    }
    assert_eq!(
        spec("render.sky").labels()[faithful_index(spec("render.sky")).unwrap()],
        "on"
    );
    assert_eq!(
        spec("render.sky").words(),
        ["on", "off"],
        "the command line's usual order"
    );
    let defaults = snapshot(&Config::default());
    let mut cfg = defaults.clone();
    assert!(!changed(spec("render.marker_scale"), &cfg, &defaults));
    spec("render.marker_scale")
        .set_number(&mut cfg, 2.0)
        .unwrap();
    assert!(changed(spec("render.marker_scale"), &cfg, &defaults));
    assert_eq!(
        selection_help(spec("render.sky"), &cfg),
        Some("The cloudy sky")
    );
    assert_eq!(
        selection_help(spec("gameplay.thrust"), &cfg),
        Some("Smoother")
    );
    assert_eq!(
        selection_help(spec("render.preset"), &cfg),
        Some("All improvements on")
    );
    common_game_settings::registry::set_existing(&mut cfg, "render.crosshair", json!(false))
        .unwrap();
    assert_eq!(
        selection_help(spec("render.preset"), &cfg),
        Some("The options match neither preset")
    );
    assert_eq!(selection_help(spec("render.fog"), &cfg), None);
}

#[test]
fn the_gamepad_walks_tabs_rows_and_back() {
    let view = View::new(false, false);
    let mut cfg = snapshot(&Config::default());
    let mut cur = Cursor::default();
    let mut nav = |cur: &mut Cursor, n| MENU.navigate(cur, &mut cfg, &view, n);
    assert_eq!(
        nav(&mut cur, Nav::Down),
        NavOut::None,
        "the first step only shows the focus"
    );
    assert_eq!(cur.focus, Some(Focus::Tabs));
    nav(&mut cur, Nav::Right);
    assert_eq!(cur.tab, 1);
    nav(&mut cur, Nav::Down);
    assert_eq!(
        cur.focus,
        Some(Focus::Row(1)),
        "the first live row, past its heading"
    );
    assert_eq!(
        nav(&mut cur, Nav::Right),
        NavOut::Changed(spec("gameplay.thrust"))
    );
    nav(&mut cur, Nav::Down);
    assert_eq!(
        cur.focus,
        Some(Focus::Row(3)),
        "@forward, past the KEYS heading"
    );
    assert_eq!(
        nav(&mut cur, Nav::Left),
        NavOut::None,
        "an action row only takes a press"
    );
    let forward = KEYS.action("forward").unwrap();
    assert_eq!(nav(&mut cur, Nav::Press), NavOut::Capture(forward));
    for _ in 0..4 {
        nav(&mut cur, Nav::Down);
    }
    assert_eq!(cur.focus, Some(Focus::Row(9)));
    assert_eq!(nav(&mut cur, Nav::Press), NavOut::Reset);
    nav(&mut cur, Nav::Down);
    assert_eq!(cur.focus, Some(Focus::Advanced));
    assert_eq!(nav(&mut cur, Nav::Press), NavOut::Advanced);
    nav(&mut cur, Nav::Up);
    assert_eq!(cur.focus, Some(Focus::Row(9)));
    nav(&mut cur, Nav::Back);
    assert_eq!(cur.focus, Some(Focus::Tabs));
    assert_eq!(nav(&mut cur, Nav::Back), NavOut::Close);
    assert_eq!(cur.focus, None);
    assert_eq!(
        get(&cfg, "gameplay.thrust"),
        Some(&json!("classic")),
        "the change landed"
    );

    // During play the startup row is skipped; a press on a slider does nothing.
    let playing = View::new(false, true);
    let mut cfg = snapshot(&Config::default());
    let mut cur = Cursor {
        tab: 1,
        focus: Some(Focus::Tabs),
    };
    MENU.navigate(&mut cur, &mut cfg, &playing, Nav::Down);
    assert_eq!(cur.focus, Some(Focus::Row(3)));
    let mut cur = Cursor {
        tab: 0,
        focus: Some(Focus::Row(7)),
    };
    assert_eq!(
        MENU.navigate(&mut cur, &mut cfg, &playing, Nav::Press),
        NavOut::None
    );
    assert_eq!(
        MENU.navigate(&mut cur, &mut cfg, &playing, Nav::Right),
        NavOut::Changed(spec("render.marker_scale"))
    );
}

#[test]
fn sliders_follow_the_pointer() {
    let mut cfg = snapshot(&Config::default());
    let scale = spec("render.marker_scale");
    assert_eq!(track_position(scale, &cfg), Some(0.2));
    assert!(slide(scale, &mut cfg, 0.5));
    assert_eq!(
        get(&cfg, "render.marker_scale"),
        Some(&json!(1.75)),
        "snapped to the step"
    );
    assert!(!slide(scale, &mut cfg, 0.52), "the same step: no change");
    let fog = spec("render.fog");
    assert_eq!(track_position(fog, &cfg), Some(0.5));
    assert!(
        !slide(fog, &mut cfg, 0.4),
        "nearest stop is the current one"
    );
    assert!(slide(fog, &mut cfg, 1.0));
    assert_eq!(get(&cfg, "render.fog"), Some(&json!(40)));
    assert!(!slide(spec("render.sky"), &mut cfg, 1.0), "not a slider");
}
