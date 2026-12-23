//! The command line's contract, on the shared fixture (`common`): flags and `--set` set
//! options for one run and never reach the player's file; the help comes from the table and
//! is checked against it.

mod common;

use common::*;
use common_game_settings::cli::{Entry, Overrides, Section, check_help, render, summary};
use common_game_settings::layered::ConfigFile;
use common_game_settings::registry::{Choice, Cli, Lit, Registry, Spec, Widget, snapshot};

/// Parse `args` the way a game's loop would: offer each to the overrides, keep the rest.
fn parse(args: &[&str]) -> Result<(Overrides, Vec<String>), String> {
    let mut overrides = Overrides::default();
    let mut theirs = Vec::new();
    let mut it = args.iter().map(|s| s.to_string());
    while let Some(arg) = it.next() {
        if !overrides.take(&REGISTRY, &arg, &mut it)? {
            theirs.push(arg);
        }
    }
    Ok((overrides, theirs))
}

fn run(args: &[&str]) -> Result<Config, String> {
    let (overrides, _) = parse(args)?;
    let mut cfg = Config::default();
    overrides.apply(&REGISTRY, &mut cfg)?;
    Ok(cfg)
}

#[test]
fn flags_and_set_reach_the_config() {
    let (overrides, theirs) = parse(&[
        "--level",
        "mc2:0",
        "--no-crosshair",
        "--fog-distance",
        "30",
        "--thrust=classic",
        "--set",
        "render.sky=false",
        "--set",
        "gameplay.jar_snap=on", // a legacy alias, through serde
        "--set",
        "gameplay.pool=5000",
        "--set",
        "gamedata=/data/game", // internal: not an option, still a config path
    ])
    .unwrap();
    assert_eq!(
        theirs,
        ["--level", "mc2:0"],
        "the game's own arguments are left to it"
    );
    let mut cfg = Config::default();
    overrides.apply(&REGISTRY, &mut cfg).unwrap();
    assert!(!cfg.render.crosshair);
    assert_eq!(cfg.render.fog, 30);
    assert_eq!(cfg.gameplay.thrust, Model::Classic);
    assert!(!cfg.render.sky);
    assert_eq!(cfg.gameplay.jar_snap, PatchArm::Patched);
    assert_eq!(cfg.gameplay.pool, Some(5000));
    assert_eq!(cfg.gamedata.as_deref(), Some("/data/game"));
    assert_eq!(overrides.paths().next(), Some("render.crosshair"));

    // In order: the later one wins. Labels work for stops and presets.
    let cfg = run(&["--crosshair", "--no-crosshair", "--crosshair"]).unwrap();
    assert!(cfg.render.crosshair);
    let cfg = run(&["--set", "render.fog=far", "--preset", "classic"]).unwrap();
    assert_eq!(cfg.render.fog, 40);
    assert_eq!(
        (cfg.render.crosshair, cfg.gameplay.thrust),
        (false, Model::Classic)
    );
    // Labels and toggle words in any case.
    let cfg = run(&[
        "--thrust",
        "Classic",
        "--set",
        "render.fog=FAR",
        "--set",
        "render.sky=OFF",
    ])
    .unwrap();
    assert_eq!(
        (cfg.gameplay.thrust, cfg.render.fog, cfg.render.sky),
        (Model::Classic, 40, false)
    );
    // ...and an enum's own names and aliases, when the text as typed isn't one; a string
    // option keeps the case it was given.
    let cfg = run(&[
        "--set",
        "gameplay.jar_snap=PATCHED",
        "--set",
        "gamedata=/Data/Game",
    ])
    .unwrap();
    assert_eq!(cfg.gameplay.jar_snap, PatchArm::Patched);
    assert_eq!(cfg.gamedata.as_deref(), Some("/Data/Game"));
    let cfg = run(&["--preset", "CLASSIC"]).unwrap();
    assert!(!cfg.render.crosshair);
    let cfg = run(&["--set", "gameplay.pool=null"]).unwrap();
    assert_eq!(cfg.gameplay.pool, None, "null clears an override");
}

#[test]
fn bad_values_are_refused_by_name() {
    let err = |args: &[&str]| run(args).unwrap_err();
    assert_eq!(err(&["--fog-distance"]), "--fog-distance needs TILES");
    assert_eq!(err(&["--thrust"]), "--thrust needs classic|enhanced");
    assert_eq!(
        err(&["--set", "render.sky"]),
        "--set render.sky: wants path=value"
    );
    assert_eq!(
        err(&["--thrust", "fast"]),
        "--thrust fast: wants classic|enhanced"
    );
    assert_eq!(
        err(&["--preset", "custom"]),
        "--preset custom: wants enhanced|classic"
    );
    assert_eq!(
        err(&["--set", "render.marker_scale=9"]),
        "--set render.marker_scale=9: wants a number from 0.5 to 3.0"
    );
    assert_eq!(
        err(&["--set", "render.skye=1"]),
        "--set render.skye=1: no option render.skye in the config"
    );
    assert_eq!(
        err(&["--fog-distance", "lots"]),
        "--fog-distance lots: wants a number or off|retail|far"
    );
    assert!(
        err(&["--set", "render.sky=maybe"]).starts_with("--set render.sky=maybe: wants on|off")
    );
    // A refused value leaves the config as it was.
    let (overrides, _) = parse(&["--fog-distance", "lots"]).unwrap();
    let mut cfg = Config::default();
    assert!(overrides.apply(&REGISTRY, &mut cfg).is_err());
    assert_eq!(cfg.render.fog, 20);
}

#[test]
fn overrides_never_reach_the_players_file() {
    let dir = std::env::temp_dir().join(format!("cgs-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = ConfigFile {
        path: dir.join("game.json"),
        version: 1,
        readme: "test".into(),
        app: "game".into(),
    };
    let mut cfg: Config = file.load(false).unwrap();
    let (overrides, _) = parse(&["--no-crosshair", "--fog-distance", "40"]).unwrap();
    overrides.apply(&REGISTRY, &mut cfg).unwrap();
    // The player changes one option in the menu; only it is written.
    cfg.render.sky = false;
    file.persist(&cfg, "render.sky").unwrap();
    let text = std::fs::read_to_string(&file.path).unwrap();
    let written: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(written, serde_json::json!({"render": {"sky": false}}));
    std::fs::remove_dir_all(&dir).unwrap();
}

const INTRO: &str = "game - a test game\n\nUsage: game [OPTIONS]\n";

const SECTIONS: &[Section] = &[
    Section {
        title: "PLAYING",
        note: Some("Settings set here last for one run."),
        entries: &[
            Entry::Own {
                flags: "--level GAME:N",
                text: "Fly a single level.",
            },
            Entry::Option("render.fog"),
            Entry::Option("render.crosshair"),
            Entry::Option("gameplay.thrust"),
            Entry::Option("render.preset"),
        ],
    },
    Section {
        title: "SETTINGS",
        note: None,
        entries: &[
            Entry::Option("render.sky"),
            Entry::Option("gameplay.pool"),
            Entry::Set,
        ],
    },
];

#[test]
fn the_help_comes_from_the_table() {
    let text = render(&REGISTRY, INTRO, SECTIONS, 80);
    let want = "\
game - a test game

Usage: game [OPTIONS]

PLAYING
  Settings set here last for one run.
  --level GAME:N            Fly a single level.
  --fog-distance TILES      How far you can see, in tiles. The original uses 20;
                            farther views look better but reveal what the
                            original kept hidden in the fog.
  --crosshair, --no-crosshair
                            Shows a cross where spells will aim.
  --thrust classic|enhanced
                            How the carpet speeds up.
  --preset enhanced|classic
";
    assert!(text.starts_with(want), "got:\n{text}");
    assert!(text.contains(format!("{:<28}Draws the cloudy sky.\n", "  --sky, --no-sky").as_str()));
    assert!(
        text.contains(format!("{:<28}How many things the world can hold", "  --pool N").as_str())
    );
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        words.contains(
            "--set PATH=VALUE Set any option for this run only, by its path in the config \
             file (for example render.sky=off). Repeatable."
        ),
        "the example is the table's first toggle"
    );
}

#[test]
fn the_set_example_avoids_advanced_options() {
    // A table whose first toggle is a cheat: the example is the first ordinary one.
    const CHEAT_FIRST: &[Spec] = &[SPECS[7], SPECS[1]];
    let registry = Registry {
        specs: CHEAT_FIRST,
        advanced: REGISTRY.advanced,
    };
    let set = [Section {
        title: "X",
        note: None,
        entries: &[Entry::Set],
    }];
    let text = render(&registry, "", &set, 80);
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert_eq!(SPECS[7].path, "gameplay.god_mode");
    assert!(words.contains("(for example render.sky=off)"), "{words}");
    // With only advanced toggles, one of those rather than none.
    const ONLY_CHEAT: &[Spec] = &[SPECS[7]];
    let registry = Registry {
        specs: ONLY_CHEAT,
        ..registry
    };
    let text = render(&registry, "", &set, 80);
    assert!(
        text.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .contains("gameplay.god_mode=off")
    );
}

#[test]
fn the_help_check_finds_what_drifted() {
    // The preset row has a flag but no help text; fixed, the layout checks out.
    let problems = check_help(&REGISTRY, INTRO, SECTIONS).unwrap_err();
    assert_eq!(problems, ["render.preset: no help text"]);
    const MISSING: &[Section] = &[Section {
        title: "X",
        note: None,
        entries: &[
            Entry::Option("render.sky"),
            Entry::Option("render.sky"),
            Entry::Option("render.marker_scale"),
            Entry::Option("render.skye"),
            Entry::Own {
                flags: "--x",
                text: "a_word_far_too_long_to_wrap_anywhere_in_eighty_columns_of_terminal_text",
            },
        ],
    }];
    let problems = check_help(&REGISTRY, INTRO, MISSING)
        .unwrap_err()
        .join("\n");
    for want in [
        "render.sky: listed more than once",
        "render.marker_scale: in the help with no flag",
        "render.skye: in the help, not in the table",
        "render.fog: --fog-distance TILES missing from the help",
        "too wide:",
    ] {
        assert!(problems.contains(want), "{want} in:\n{problems}");
    }
}

#[test]
fn the_table_check_covers_flags() {
    const BAD: &[Spec] = &[
        Spec {
            path: "render.fog",
            widget: Widget::Stops(&[]),
            cli: Cli::Switch {
                on: "--fog",
                off: "--no-fog",
            },
            ..Spec::NEW
        },
        Spec {
            path: "gameplay.pool",
            cli: Cli::Value {
                flag: "--fog",
                meta: "",
            },
            ..Spec::NEW
        },
        Spec {
            path: "render.sky",
            faithful: common_game_settings::registry::Lit::Bool(true),
            cli: Cli::Value {
                flag: "sky",
                meta: "X",
            },
            ..Spec::NEW
        },
        Spec {
            path: "gameplay.thrust",
            widget: Widget::Choice(&[
                Choice {
                    value: Lit::Str("classic"),
                    label: "Classic",
                    help: "",
                },
                Choice {
                    value: Lit::Str("enhanced"),
                    label: "CLASSIC",
                    help: "",
                },
            ]),
            faithful: Lit::Str("classic"),
            ..Spec::NEW
        },
    ];
    let problems = Registry {
        specs: BAD,
        advanced: &[],
    }
    .check::<Config>(&["render", "gameplay", "keys", "gamedata"])
    .unwrap_err()
    .join("\n");
    for want in [
        "render.fog: a switch flag on an option that isn't a toggle",
        "gameplay.pool: --fog needs a name for its value",
        "gameplay.pool: --fog is taken",
        "render.sky: \"sky\" is not a --flag",
        "gameplay.thrust: two selections labelled \"CLASSIC\"",
    ] {
        assert!(problems.contains(want), "{want} in:\n{problems}");
    }
}

#[test]
fn the_summary_lists_every_option() {
    let mut cfg = Config::default();
    cfg.render.fog = 0;
    let text = summary(&REGISTRY, &snapshot(&cfg));
    println!("{text}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "RENDER · PRESET");
    let line = |label: &str| {
        lines
            .iter()
            .find(|l| {
                let rest: String = l.chars().skip(4).collect();
                rest.starts_with(&format!("{label} "))
            })
            .unwrap_or_else(|| panic!("{label} in:\n{text}"))
            .to_string()
    };
    assert!(
        line("sky").starts_with("    sky "),
        "on its original value: no mark"
    );
    assert!(line("sky").contains("(*on, off)"));
    assert!(line("sky").ends_with("[key F6 | --sky, --no-sky | render.sky]"));
    let fog = line("fog");
    assert!(fog.starts_with("  • fog "), "{fog}");
    assert!(
        fog.contains("off (no fog)") && fog.contains("(faithful 20 tiles)"),
        "{fog}"
    );
    assert!(line("thrust").contains("(*classic, enhanced)"));
    assert!(line("thrust").ends_with("(startup)"));
    assert!(line("preset").contains("(enhanced, *classic, custom)"));
    assert!(
        line("entity pool").contains("unset") && line("entity pool").contains("(faithful unset)")
    );
}
