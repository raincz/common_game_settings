//! Where a game keeps its four kinds of files, and the environment variables that move them.
//!
//! | Kind | Variable | Standard default (under the game folder) |
//! |---|---|---|
//! | the config files (`<name>.json` and `.defaults`) | `<PREFIX>_CONFIG_DIR` | `.` |
//! | save slots and other player history | `<PREFIX>_SAVES_DIR` | `saves` |
//! | the original game data | `<PREFIX>_GAMEDATA` | `gamedata` |
//! | baked (generated, regenerable) data | `<PREFIX>_BAKED_DIR` | `baked` |
//!
//! **Portable by default.** One folder holds the whole game and can be moved or copied to
//! another machine as it is. Retail packaging is expected to be flat: the binaries, with the
//! data beside them. The library says where things live; what goes in them (save formats,
//! data layout) is the game's business.
//!
//! **The game folder** is, in order:
//! 1. `<PREFIX>_ROOT`, when set: a launcher living elsewhere forces it;
//! 2. the working directory, when it already looks like the game folder (it holds the game
//!    data folder, the baked folder or the player's config file): a development run from a
//!    source checkout, or a launcher that set the working directory;
//! 3. the executable's own folder: a double-click in a flat package, which a file manager
//!    often starts in the home folder.
//!
//! **The game sets its layout:** the defaults above are the standard; [`Paths::with_dir`]
//! changes any of them, so an established game keeps its folder names and its players'
//! files.
//!
//! **Values are used as given.** A path, absolute or relative to the working directory, with
//! nothing expanded: no `$VAR`, no `~`. Unset or empty means the default. A packager who
//! wants an XDG layout (or a Flatpak, Snap or Docker image) sets the per-kind variables in a
//! wrapper; the library resolves no platform directories.

use std::path::{Path, PathBuf};

/// The kinds of files a game keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Config,
    Saves,
    Gamedata,
    Baked,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Config, Kind::Saves, Kind::Gamedata, Kind::Baked];

    /// The variable's suffix after `<PREFIX>_`.
    pub const fn suffix(self) -> &'static str {
        match self {
            Kind::Config => "CONFIG_DIR",
            Kind::Saves => "SAVES_DIR",
            Kind::Gamedata => "GAMEDATA",
            Kind::Baked => "BAKED_DIR",
        }
    }

    /// The standard default folder, relative to the game folder.
    pub const fn default_dir(self) -> &'static str {
        match self {
            Kind::Config => ".",
            Kind::Saves => "saves",
            Kind::Gamedata => "gamedata",
            Kind::Baked => "baked",
        }
    }

    const fn index(self) -> usize {
        self as usize
    }
}

/// A game's file locations: its variable prefix (`MGC` reads `MGC_SAVES_DIR` …), its config
/// file name (`mgcarpet.json`) and each kind's default folder.
#[derive(Debug, Clone)]
pub struct Paths {
    pub prefix: &'static str,
    pub config_name: &'static str,
    /// Each kind's default folder relative to the game folder, indexed by [`Kind`].
    pub dirs: [&'static str; 4],
}

impl Paths {
    /// The standard layout.
    pub const fn new(prefix: &'static str, config_name: &'static str) -> Self {
        Paths {
            prefix,
            config_name,
            dirs: [
                Kind::Config.default_dir(),
                Kind::Saves.default_dir(),
                Kind::Gamedata.default_dir(),
                Kind::Baked.default_dir(),
            ],
        }
    }

    /// The same, with `kind`'s default folder (relative to the game folder) set to `dir`.
    pub const fn with_dir(mut self, kind: Kind, dir: &'static str) -> Self {
        self.dirs[kind.index()] = dir;
        self
    }

    /// `kind`'s default folder, relative to the game folder.
    pub const fn default_dir(&self, kind: Kind) -> &'static str {
        self.dirs[kind.index()]
    }

    /// The variable that moves `kind`.
    pub fn var(&self, kind: Kind) -> String {
        format!("{}_{}", self.prefix, kind.suffix())
    }

    /// The variable that forces the game folder.
    pub fn root_var(&self) -> String {
        format!("{}_ROOT", self.prefix)
    }

    /// The game folder: `<PREFIX>_ROOT` as given, else `.` when the working directory looks
    /// like the game folder, else the executable's folder, else `.`.
    pub fn root(&self) -> PathBuf {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf));
        self.find_root(
            env_path(&self.root_var()),
            Path::new("."),
            exe_dir.as_deref(),
        )
    }

    /// Does `dir` look like this game's folder: does it hold the game data folder, the baked
    /// folder or the player's config file (each at its default place)?
    pub fn is_root(&self, dir: &Path) -> bool {
        dir.join(self.default_dir(Kind::Gamedata)).is_dir()
            || dir.join(self.default_dir(Kind::Baked)).is_dir()
            || dir
                .join(self.default_dir(Kind::Config))
                .join(self.config_name)
                .is_file()
    }

    /// The folder for `kind`: the variable's value as given, else the default folder under
    /// [`Paths::root`].
    pub fn dir(&self, kind: Kind) -> PathBuf {
        match env_path(&self.var(kind)) {
            Some(dir) => dir,
            None => under(&self.root(), self.default_dir(kind)),
        }
    }

    /// Every kind's folder, with the game folder found once.
    pub fn dirs(&self) -> [PathBuf; 4] {
        let root = self.root();
        Kind::ALL.map(|kind| {
            env_path(&self.var(kind)).unwrap_or_else(|| under(&root, self.default_dir(kind)))
        })
    }

    /// The player's config file (a `--config` flag, where a game has one, overrides it).
    pub fn config_file(&self) -> PathBuf {
        self.dir(Kind::Config).join(self.config_name)
    }

    /// The game folder from its three sources, testable without touching the process.
    fn find_root(&self, forced: Option<PathBuf>, cwd: &Path, exe_dir: Option<&Path>) -> PathBuf {
        if let Some(root) = forced {
            return root;
        }
        if self.is_root(cwd) {
            return cwd.to_path_buf();
        }
        exe_dir.map_or_else(|| cwd.to_path_buf(), Path::to_path_buf)
    }
}

/// `dir` under `root`, kept as short as the old cwd-relative form when `root` is `.`
/// (`saves`, not `./saves`), so paths in messages stay as they were.
fn under(root: &Path, dir: &str) -> PathBuf {
    match (root == Path::new("."), dir == ".") {
        (true, _) => PathBuf::from(dir),
        (false, true) => root.to_path_buf(),
        (false, false) => root.join(dir),
    }
}

/// A variable's path, or None when it is unset or empty. Nothing is expanded.
fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// A variable's path, or `default` when it is unset or empty. Nothing is expanded.
pub fn from_env(var: &str, default: &str) -> PathBuf {
    env_path(var).unwrap_or_else(|| PathBuf::from(default))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Set means used as given, absolute or relative, nothing expanded; unset or empty means
    /// the default.
    #[test]
    fn env_values_are_used_as_given() {
        let paths = Paths::new("CGS_PATHS_TEST_ONLY", "game.json");
        let var = paths.var(Kind::Baked);
        assert_eq!(var, "CGS_PATHS_TEST_ONLY_BAKED_DIR");
        // SAFETY: no other test reads or writes this variable.
        unsafe { std::env::set_var(&var, "") };
        assert_eq!(
            paths.dir(Kind::Baked),
            under(&paths.root(), "baked"),
            "empty = unset"
        );
        unsafe { std::env::set_var(&var, "/var/cache/game") };
        assert_eq!(paths.dir(Kind::Baked), PathBuf::from("/var/cache/game"));
        unsafe { std::env::set_var(&var, "$HOME/~x") };
        assert_eq!(
            paths.dir(Kind::Baked),
            PathBuf::from("$HOME/~x"),
            "no expansion"
        );
        unsafe { std::env::remove_var(&var) };
    }

    /// The root variable is the game folder as given, and the defaults resolve under it.
    #[test]
    fn the_root_variable_forces_the_game_folder() {
        let paths = Paths::new("CGS_ROOT_TEST_ONLY", "game.json");
        let var = paths.root_var();
        assert_eq!(var, "CGS_ROOT_TEST_ONLY_ROOT");
        // SAFETY: no other test reads or writes this test's variables.
        unsafe { std::env::set_var(&var, "/opt/game") };
        assert_eq!(paths.root(), PathBuf::from("/opt/game"));
        assert_eq!(paths.dir(Kind::Saves), PathBuf::from("/opt/game/saves"));
        assert_eq!(paths.dir(Kind::Config), PathBuf::from("/opt/game"));
        assert_eq!(paths.config_file(), PathBuf::from("/opt/game/game.json"));
        // A per-kind variable still wins, and is used as given.
        let saves = paths.var(Kind::Saves);
        unsafe { std::env::set_var(&saves, "elsewhere") };
        assert_eq!(paths.dir(Kind::Saves), PathBuf::from("elsewhere"));
        unsafe { std::env::remove_var(&saves) };
        unsafe { std::env::remove_var(&var) };
    }

    /// A fresh, empty scratch folder for one test.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cgs-paths-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A working directory holding the data folder, the baked folder or the config file is
    /// the game folder; one holding none of them gives way to the executable's folder.
    #[test]
    fn the_working_directory_counts_only_when_it_looks_like_the_game() {
        let paths = Paths::new("CGS_UNUSED", "game.json");
        let base = scratch("cwd");
        let exe = base.join("exe");
        for (name, make) in [
            (
                "data",
                (|d: &Path| std::fs::create_dir(d.join("gamedata")).unwrap()) as fn(&Path),
            ),
            ("baked", |d| std::fs::create_dir(d.join("baked")).unwrap()),
            ("config", |d| {
                std::fs::write(d.join("game.json"), "{}").unwrap()
            }),
        ] {
            let cwd = base.join(name);
            std::fs::create_dir(&cwd).unwrap();
            assert_eq!(
                paths.find_root(None, &cwd, Some(&exe)),
                exe,
                "{name}: empty"
            );
            make(&cwd);
            assert_eq!(
                paths.find_root(None, &cwd, Some(&exe)),
                cwd,
                "{name}: marked"
            );
        }
        // A saves folder alone is no claim: saves can't be read without the game.
        let cwd = base.join("saves-only");
        std::fs::create_dir_all(cwd.join("saves")).unwrap();
        assert_eq!(paths.find_root(None, &cwd, Some(&exe)), exe);
        // No executable folder at all: the working directory after all.
        assert_eq!(paths.find_root(None, &cwd, None), cwd);
        // Forced beats a working directory that looks like the game.
        let marked = base.join("data");
        let forced = PathBuf::from("/forced");
        assert_eq!(
            paths.find_root(Some(forced.clone()), &marked, Some(&exe)),
            forced
        );
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// A game's own layout moves its defaults, and the check for the game folder follows it.
    #[test]
    fn a_game_sets_its_own_layout() {
        const PATHS: Paths = Paths::new("CGS_UNUSED", "game.json")
            .with_dir(Kind::Baked, "assets/baked")
            .with_dir(Kind::Config, "config");
        assert_eq!(PATHS.default_dir(Kind::Baked), "assets/baked");
        assert_eq!(PATHS.default_dir(Kind::Saves), "saves");
        let base = scratch("layout");
        let exe = base.join("exe");
        std::fs::create_dir(base.join("baked")).unwrap();
        assert_eq!(
            PATHS.find_root(None, &base, Some(&exe)),
            exe,
            "standard name"
        );
        std::fs::create_dir_all(base.join("assets/baked")).unwrap();
        assert_eq!(
            PATHS.find_root(None, &base, Some(&exe)),
            base,
            "the game's name"
        );
        std::fs::remove_dir_all(&base).unwrap();
        assert_eq!(
            under(Path::new("/g"), "assets/baked"),
            PathBuf::from("/g/assets/baked")
        );
        assert_eq!(under(Path::new("."), "."), PathBuf::from("."));
        assert_eq!(under(Path::new("."), "saves"), PathBuf::from("saves"));
    }
}
