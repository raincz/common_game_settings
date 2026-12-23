//! The test fixture: a small config shaped like a real port's (plain toggles, an enum toggle
//! with legacy aliases, a choice, a float slider, whole-number stops, an optional override,
//! a preset row, internal state that isn't an option) and its table.
#![allow(dead_code)]

use common_game_settings::registry::{
    Choice, Class, Cli, Lit, Mutability, Preset, Registry, Spec, Stop, Widget,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum PatchArm {
    #[default]
    #[serde(alias = "off")]
    Retail,
    #[serde(alias = "on")]
    Patched,
}

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Model {
    Classic,
    #[default]
    Enhanced,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Render {
    pub sky: bool,
    pub crosshair: bool,
    pub fog: u32,
    pub marker_scale: f32,
}

impl Default for Render {
    fn default() -> Self {
        Render {
            sky: true,
            crosshair: true,
            fog: 20,
            marker_scale: 1.0,
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Gameplay {
    pub thrust: Model,
    pub jar_snap: PatchArm,
    pub god_mode: bool,
    pub pool: Option<u32>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub render: Render,
    pub gameplay: Gameplay,
    pub keys: BTreeMap<String, String>,
    pub gamedata: Option<String>,
}

pub const PATCH_ARM: [Lit; 2] = [Lit::Str("retail"), Lit::Str("patched")];

pub fn fog_text(v: &Value) -> String {
    match v.as_u64() {
        Some(0) => "off (no fog)".into(),
        Some(n) => format!("{n} tiles"),
        None => "?".into(),
    }
}

pub const SPECS: &[Spec] = &[
    Spec {
        path: "render.preset",
        domain: "render",
        group: "render · preset",
        label: "preset",
        widget: Widget::Presets {
            presets: &[
                Preset {
                    label: "enhanced",
                    help: "All improvements on",
                    values: &[
                        ("render.crosshair", Lit::Bool(true)),
                        ("gameplay.thrust", Lit::Str("enhanced")),
                    ],
                },
                Preset {
                    label: "classic",
                    help: "As the original",
                    values: &[
                        ("render.crosshair", Lit::Bool(false)),
                        ("gameplay.thrust", Lit::Str("classic")),
                    ],
                },
            ],
            custom: "The options match neither preset",
        },
        faithful: Lit::Str("classic"),
        cli: Cli::Value {
            flag: "--preset",
            meta: "",
        },
        ..Spec::NEW
    },
    Spec {
        path: "render.sky",
        domain: "render",
        group: "render · preference",
        label: "sky",
        help: "Draws the cloudy sky.",
        widget: Widget::toggle(["A plain colour", "The cloudy sky"]),
        faithful: Lit::Bool(true),
        key: Some("F6"),
        cli: Cli::Switch {
            on: "--sky",
            off: "--no-sky",
        },
        ..Spec::NEW
    },
    Spec {
        path: "render.crosshair",
        domain: "render",
        group: "render · enhancement",
        label: "crosshair",
        class: Class::Enhancement,
        help: "Shows a cross where spells will aim.",
        widget: Widget::toggle(["No crosshair", "A crosshair"]),
        faithful: Lit::Bool(false),
        cli: Cli::Switch {
            on: "--crosshair",
            off: "--no-crosshair",
        },
        ..Spec::NEW
    },
    Spec {
        path: "render.fog",
        domain: "render",
        group: "render · preference",
        label: "fog",
        widget: Widget::Stops(&[
            Stop {
                value: Lit::Int(0),
                label: "off",
            },
            Stop {
                value: Lit::Int(20),
                label: "retail",
            },
            Stop {
                value: Lit::Int(40),
                label: "far",
            },
        ]),
        help: "How far you can see, in tiles. The original uses 20; farther views look better \
               but reveal what the original kept hidden in the fog.",
        faithful: Lit::Int(20),
        show: Some(fog_text),
        cli: Cli::Value {
            flag: "--fog-distance",
            meta: "TILES",
        },
        ..Spec::NEW
    },
    Spec {
        path: "render.marker_scale",
        domain: "render",
        group: "render · enhancement",
        label: "marker scale",
        class: Class::Enhancement,
        widget: Widget::Slider {
            min: 0.5,
            max: 3.0,
            step: 0.25,
        },
        faithful: Lit::Float(1.0),
        ..Spec::NEW
    },
    Spec {
        path: "gameplay.thrust",
        domain: "gameplay",
        group: "gameplay · controls",
        label: "thrust",
        class: Class::Enhancement,
        widget: Widget::Choice(&[
            Choice {
                value: Lit::Str("classic"),
                label: "classic",
                help: "As the original",
            },
            Choice {
                value: Lit::Str("enhanced"),
                label: "enhanced",
                help: "Smoother",
            },
        ]),
        help: "How the carpet speeds up.",
        faithful: Lit::Str("classic"),
        cli: Cli::Value {
            flag: "--thrust",
            meta: "",
        },
        mutability: Mutability::Startup,
        ..Spec::NEW
    },
    Spec {
        path: "gameplay.jar_snap",
        domain: "gameplay",
        group: "gameplay · patches",
        label: "jar snap",
        class: Class::Patch,
        widget: Widget::Toggle {
            values: PATCH_ARM,
            help: ["Jars float", "Jars follow the ground"],
        },
        faithful: Lit::Str("retail"),
        ..Spec::NEW
    },
    Spec {
        path: "gameplay.god_mode",
        domain: "gameplay",
        group: "gameplay · cheat",
        label: "god mode",
        class: Class::Cheat,
        widget: Widget::toggle(["Mortal", "Invulnerable"]),
        faithful: Lit::Bool(false),
        persists: false,
        ..Spec::NEW
    },
    Spec {
        path: "gameplay.pool",
        domain: "gameplay",
        group: "gameplay · cheat",
        label: "entity pool",
        help: "How many things the world can hold at once.",
        class: Class::Cheat,
        cli: Cli::Value {
            flag: "--pool",
            meta: "N",
        },
        ..Spec::NEW
    },
];

pub const REGISTRY: Registry = Registry {
    specs: SPECS,
    advanced: &["gameplay · patches", "gameplay · cheat"],
};

pub const INTERNAL: &[&str] = &["keys", "gamedata"];

pub fn spec(path: &str) -> &'static Spec {
    REGISTRY.get(path).expect("a row")
}
