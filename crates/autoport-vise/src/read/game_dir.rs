//! The title folder: the one holding the title's executable and archives.
//!
//! It is found the way VISE finds it (`plugins/runner_paths.hpp` `find_game_root`, `plugins/vodka_paths.hpp`), with the
//! game image's own file and the user's `title_dir` setting tried first.

use std::path::{Path, PathBuf};
use std::{fmt, fs};

use autoport_core::names::Name as _;
use autoport_core::read::title::EXE;

/// What the search may look at besides the disk.
pub struct Hints<'a> {
    /// `title_dir` from `settings.json`.
    pub setting: Option<PathBuf>,
    /// The game image's file, when Windows knows it as a module.
    pub image: Option<PathBuf>,
    pub exe: Option<PathBuf>,
    /// The runner folder (VISE's base folder).
    pub runner: &'a Path,
    pub env: &'a dyn Fn(&str) -> Option<PathBuf>,
    pub cwd: Option<PathBuf>,
}

impl fmt::Debug for Hints<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hints")
            .field("setting", &self.setting)
            .field("image", &self.image)
            .field("exe", &self.exe)
            .field("runner", &self.runner)
            .field("cwd", &self.cwd)
            .finish_non_exhaustive()
    }
}

/// Whether `dir` holds the title's executable (any case, as VISE accepts it).
#[must_use]
#[expect(
    clippy::disallowed_methods,
    reason = "the host: the title folder is looked for on the disk"
)]
pub fn is_title_dir(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|rd| {
        rd.flatten().any(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(EXE))
                && e.file_type().is_ok_and(|t| t.is_file())
        })
    })
}

/// `dir` or one of the sub-folders VISE also tries, if it is the title folder.
fn probe(dir: &Path, tried: &mut Vec<PathBuf>) -> Option<PathBuf> {
    if !dir.is_absolute() {
        return None;
    }
    for c in [
        dir.to_path_buf(),
        dir.join("game"),
        dir.join("VI"),
        dir.join("content"),
    ] {
        if is_title_dir(&c) {
            return Some(c);
        }
        tried.push(c);
    }
    None
}

/// First line of a `game-dir.txt`, without BOM, blanks or quotes.
#[must_use]
pub fn read_game_dir_txt(text: &str) -> Option<PathBuf> {
    let line = text.trim_start_matches('\u{feff}').lines().next()?.trim();
    let line = line
        .strip_prefix('"')
        .and_then(|l| l.strip_suffix('"'))
        .unwrap_or(line);
    (!line.is_empty()).then(|| PathBuf::from(line))
}

autoport_core::names! {
    /// A key of a launcher's config that holds the title's folder, in the order they are looked for.
    LauncherKey {
        GameDir = "gameDir",
        GameDirSnake = "game_dir",
        GamePath = "gamePath",
        GamePathSnake = "game_path",
        InstallDir = "installDir",
        TitleDir = "titleDir",
    }
}

/// The game folder a VODKA or Tequila `launcher-config.json` names, under any of the keys VISE
/// accepts, at any depth.
#[must_use]
pub fn read_launcher_config(text: &str) -> Option<PathBuf> {
    fn walk(v: &serde_json::Value) -> Option<PathBuf> {
        match v {
            serde_json::Value::Object(m) => LauncherKey::ALL
                .iter()
                .find_map(|k| {
                    m.get(k.as_str())?
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(PathBuf::from)
                })
                .or_else(|| m.values().find_map(walk)),
            serde_json::Value::Array(a) => a.iter().find_map(walk),
            _ => None,
        }
    }
    walk(&serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?)
}

/// No title folder was found: every folder and file tried, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotFound {
    pub tried: Vec<PathBuf>,
}

impl fmt::Display for NotFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tried: Vec<String> = self.tried.iter().map(|p| p.display().to_string()).collect();
        write!(
            f,
            "{EXE} not found; set \"title_dir\" in settings.json. Tried: {}",
            tried.join(", ")
        )
    }
}

impl std::error::Error for NotFound {}

/// The title folder, and every folder tried when none was found.
///
/// # Errors
/// No candidate holds the executable; the error lists what was tried.
#[expect(
    clippy::disallowed_methods,
    reason = "the host: the title folder is looked for on the disk"
)]
pub fn find(h: &Hints<'_>) -> Result<PathBuf, NotFound> {
    let mut tried = Vec::new();
    for d in &direct_dirs(h) {
        if let Some(found) = probe(d, &mut tried) {
            return Ok(found);
        }
    }
    for d in txt_dirs(h).iter().filter(|d| d.is_absolute()) {
        let file = d.join("game-dir.txt");
        let named = fs::read_to_string(&file)
            .ok()
            .and_then(|t| read_game_dir_txt(&t));
        tried.push(file);
        if let Some(found) = named.and_then(|n| probe(&n, &mut tried)) {
            return Ok(found);
        }
    }
    for file in launcher_configs(h) {
        let named = fs::read_to_string(&file)
            .ok()
            .and_then(|t| read_launcher_config(&t));
        tried.push(file);
        if let Some(found) = named.and_then(|n| probe(&n, &mut tried)) {
            return Ok(found);
        }
    }
    if let Some(found) = h.cwd.as_deref().and_then(|c| probe(c, &mut tried)) {
        return Ok(found);
    }
    Err(NotFound { tried })
}

fn folder_of(file: Option<&Path>) -> Option<PathBuf> {
    file.and_then(Path::parent).map(Path::to_path_buf)
}

fn exe_dir(h: &Hints<'_>) -> Option<PathBuf> {
    folder_of(h.exe.as_deref())
}

/// Folders that may be the title folder themselves, in VISE's order.
fn direct_dirs(h: &Hints<'_>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    dirs.extend(h.setting.clone());
    dirs.extend(folder_of(h.image.as_deref()));
    for var in ["VISE_GAME_DIR", "LARP_GAME_DIR"] {
        dirs.extend((h.env)(var));
    }
    dirs.extend(folder_of((h.env)("VICTORY_GAME_EXE").as_deref()));
    dirs.extend(h.exe.clone());
    dirs.extend(exe_dir(h));
    dirs.push(h.runner.to_path_buf());
    dirs.extend(h.runner.parent().map(Path::to_path_buf));
    dirs
}

/// Folders that may hold a `game-dir.txt` naming the title folder.
fn txt_dirs(h: &Hints<'_>) -> Vec<PathBuf> {
    let local = (h.env)("LOCALAPPDATA");
    let roaming = (h.env)("APPDATA");
    let mut dirs: Vec<PathBuf> = vec![h.runner.to_path_buf()];
    dirs.extend(h.runner.parent().map(Path::to_path_buf));
    dirs.extend(h.exe.clone());
    dirs.extend(exe_dir(h));
    dirs.extend(local.as_ref().map(|l| l.join("Darner")));
    dirs.extend(roaming.as_ref().map(|r| r.join("Darner")));
    dirs.extend(local.as_ref().map(|l| l.join("Hustler")));
    dirs
}

/// VODKA's and its fork Tequila's `launcher-config.json`, the running one's launcher first.
fn launcher_configs(h: &Hints<'_>) -> Vec<PathBuf> {
    let tequila_host = h
        .exe
        .as_deref()
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_ascii_lowercase().starts_with("tequila"));
    let mut configs = Vec::new();
    if let Some(r) = (h.env)("APPDATA") {
        let tequila = r.join("app.tequila.launcher").join("launcher-config.json");
        let vodka = r.join("app.skuza.vodka").join("launcher-config.json");
        if tequila_host {
            configs.extend([tequila, vodka]);
        } else {
            configs.extend([vodka, tequila]);
        }
    }
    if let Some(l) = (h.env)("LOCALAPPDATA") {
        configs.extend([
            l.join("VODKA").join("launcher-config.json"),
            l.join("app.skuza.vodka").join("launcher-config.json"),
        ]);
    }
    configs
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::disallowed_methods,
        reason = "tests write their fixtures to the disk"
    )]
    use super::*;

    #[test]
    fn reads_the_launchers_files() {
        assert_eq!(
            read_game_dir_txt("\u{feff} \"D:\\VI\\game\" \r\nx"),
            Some(PathBuf::from("D:\\VI\\game"))
        );
        assert_eq!(read_game_dir_txt("  \n"), None);
        assert_eq!(
            read_launcher_config(r#"{"ui":{"theme":1},"paths":{"gameDir":"E:\\Xbox\\VI"}}"#),
            Some(PathBuf::from("E:\\Xbox\\VI"))
        );
        assert_eq!(read_launcher_config(r#"{"game_dir":""}"#), None);
        assert_eq!(read_launcher_config("not json"), None);
    }

    #[test]
    fn search_order() {
        let root = std::env::temp_dir().join(format!("autoport-gamedir-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        let runner = root.join("VODKA");
        let game = root.join("Xbox").join("VI");
        let appdata = root.join("Roaming");
        fs::create_dir_all(runner.join("plugins")).unwrap();
        fs::create_dir_all(game.join("content")).unwrap();
        fs::write(game.join("content").join("Game_Scarlett_Master.EXE"), b"").unwrap();
        let none = |_: &str| None;
        let mut h = Hints {
            setting: None,
            image: None,
            exe: Some(runner.join("vodka.exe")),
            runner: &runner,
            env: &none,
            cwd: None,
        };
        let err = find(&h).unwrap_err().to_string();
        assert!(err.contains("game-dir.txt"), "{err}");

        // VODKA's launcher config, under %APPDATA%.
        fs::create_dir_all(appdata.join("app.skuza.vodka")).unwrap();
        fs::write(
            appdata.join("app.skuza.vodka").join("launcher-config.json"),
            serde_json::json!({ "gameDir": game }).to_string(),
        )
        .unwrap();
        let env = |k: &str| (k == "APPDATA").then(|| appdata.clone());
        h.env = &env;
        assert_eq!(find(&h).unwrap(), game.join("content"));

        // game-dir.txt beside the runner comes before the launcher config.
        let other = root.join("other");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join(EXE), b"").unwrap();
        fs::write(runner.join("game-dir.txt"), other.to_str().unwrap()).unwrap();
        assert_eq!(find(&h).unwrap(), other);

        // The setting comes first of all; a relative one is ignored.
        h.setting = Some(game.join("content"));
        assert_eq!(find(&h).unwrap(), game.join("content"));
        h.setting = Some(PathBuf::from("relative"));
        assert_eq!(find(&h).unwrap(), other);
        fs::remove_dir_all(&root).unwrap();
    }
}
