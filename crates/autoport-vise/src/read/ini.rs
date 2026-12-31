//! Where VISE on Windows reads `packages\` and `scripts\`, from its config files, as VISE does.
//!
//! - vise-vfs, which reads the package's `stream\`, `overrides\` and `patches\`, uses
//!   `packages_dir` in `[vfs]` of `vise-vfs.ini` (the runner folder's, else `plugins\`'s), relative
//!   to the runner folder; default `packages` (`plugins/vise-vfs/src/plugin_entry.cpp`,
//!   `vfs_config.hpp`).
//! - vise-textures always reads `<runner>\packages` (`plugins/vise-textures/src/runtime.cpp`).
//! - Core and Luau read the `packages` folder beside `scripts_dir` of `vise.ini`'s `[vise]`
//!   (`core/src/core_config.cpp`, `mod_package.hpp`, `packages_root_for_scripts`).
//! - Core loads the plugins in `plugins_dir` of `vise.ini`'s `[vise]`, default `plugins`
//!   (`core/src/core_dll.cpp`): vise-vfs's folder, and its table merge helper's.

use std::fs;
use std::path::{Path, PathBuf};

/// VISE's own name of the folder, and `scripts_dir`'s default.
const PACKAGES: &str = "packages";
const SCRIPTS: &str = "scripts";
/// `plugins_dir`'s default.
const PLUGINS: &str = "plugins";
/// VISE core's config file in the runner folder.
const VISE_INI: &str = "vise.ini";
/// vise-vfs reads no config file larger than this.
const MAX_VFS_INI: u64 = 1 << 20;

fn trim(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\r'])
}

fn strip_bom(s: &str) -> &str {
    s.strip_prefix('\u{feff}').unwrap_or(s)
}

/// `vise.ini`'s comment rule (`strip_config_comment`): from the first `#` or `;`, unless it is in
/// a quoted value.
fn strip_core_comment(line: &str) -> &str {
    let Some(comment) = line.find(['#', ';']) else {
        return trim(line);
    };
    if let Some(eq) = line.find('=').filter(|&eq| eq < comment) {
        let after = &line[eq + 1..];
        let open = after.len() - after.trim_start_matches([' ', '\t', '\r']).len();
        if after[open..].starts_with('"') {
            let start = eq + 1 + open;
            for (i, _) in line.match_indices('"').filter(|&(i, _)| i > start) {
                let rest = line[i + 1..].trim_start_matches([' ', '\t', '\r']);
                if rest.is_empty() || rest.starts_with(['#', ';']) {
                    return trim(&line[..=i]);
                }
            }
        }
    }
    trim(&line[..comment])
}

/// `is_safe_relative_subdir`.
fn safe_relative(v: &str) -> bool {
    !v.is_empty()
        && !v.bytes().any(|b| b.is_ascii_control() || b == b':')
        && !v.starts_with(['/', '\\'])
        && !v.split(['/', '\\']).any(|s| s == "..")
}

/// `scripts_dir` of `vise.ini`'s text, as VISE's core reads it: `None` for the default.
#[must_use]
pub fn scripts_dir(ini: &str) -> Option<String> {
    core_dir(ini, CoreKey::ScriptsDir)
}

/// The plugins folder of VISE in `runner`: `plugins_dir` of its `vise.ini`, as VISE's core reads
/// it, else `plugins`.
#[must_use]
#[expect(clippy::disallowed_methods, reason = "the host: VISE's settings files")]
pub fn plugins(runner: &Path) -> PathBuf {
    let dir = fs::read_to_string(runner.join(VISE_INI))
        .ok()
        .and_then(|t| core_dir(&t, CoreKey::PluginsDir))
        .unwrap_or_else(|| PLUGINS.to_owned());
    runner.join(dir)
}

autoport_core::names! {
    /// A folder key of `vise.ini`'s `[vise]`.
    CoreKey {
        ScriptsDir = "scripts_dir",
        PluginsDir = "plugins_dir",
    }
}

/// The folder `key` of `vise.ini`'s text names, as VISE's core reads it: `None` for the default.
fn core_dir(ini: &str, key: CoreKey) -> Option<String> {
    let mut in_vise = true;
    let mut out = None;
    for raw in strip_bom(ini).split('\n') {
        let line = strip_core_comment(raw);
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            if !line.ends_with(']') || line.len() < 2 {
                return None; // a malformed file: VISE uses its defaults
            }
            let section = trim(&line[1..line.len() - 1]).to_ascii_lowercase();
            match section.as_str() {
                "vise" => in_vise = true,
                "luau" | "dev_bridge" => in_vise = false,
                _ if line == "[tracer]" => in_vise = false,
                _ => return None,
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if in_vise && trim(k).eq_ignore_ascii_case(key.as_str()) && safe_relative(trim(v)) {
            out = Some(trim(v).to_owned());
        }
    }
    out
}

/// `packages_root_for_scripts`: the `packages` folder beside `scripts_dir`.
#[must_use]
pub fn packages_beside(runner: &Path, scripts_dir: &str) -> PathBuf {
    let parts: Vec<&str> = scripts_dir
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    let mut at = runner.to_path_buf();
    for p in parts.iter().take(parts.len().saturating_sub(1)) {
        at.push(p);
    }
    at.join(PACKAGES)
}

/// vise-vfs's comment rule (`strip_inline_comment`): from a `#` or `;` outside quotes.
fn strip_vfs_comment(line: &str) -> &str {
    let mut quote = None;
    for (i, c) in line.char_indices() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
            }
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '#' || c == ';' => return &line[..i],
            None => {}
        }
    }
    line
}

/// `packages_dir` of `vise-vfs.ini`'s text, as vise-vfs reads it: `None` for the default.
#[must_use]
pub fn vfs_packages_dir(ini: &str) -> Option<String> {
    let mut in_vfs = true;
    let mut out = None;
    for raw in strip_bom(ini).split('\n') {
        let line = trim(strip_vfs_comment(raw));
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            if let Some(close) = rest.find(']') {
                in_vfs = trim(&rest[..close]).eq_ignore_ascii_case("vfs");
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if !in_vfs || !trim(k).eq_ignore_ascii_case("packages_dir") {
            continue;
        }
        // `unquote_path`
        let mut v = trim(v);
        if v.len() >= 2
            && ((v.starts_with('"') && v.ends_with('"'))
                || (v.starts_with('\'') && v.ends_with('\'')))
        {
            v = trim(&v[1..v.len() - 1]);
        }
        if !v.is_empty() && !v.bytes().any(|b| b.is_ascii_control()) {
            out = Some(v.to_owned());
        }
    }
    out
}

/// Where each part of VISE in `runner` reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    /// vise-vfs's `packages` folder: where the package goes.
    pub packages: PathBuf,
    /// Luau's `packages` folder.
    pub luau_packages: PathBuf,
    /// vise-textures's `packages` folder.
    pub textures_packages: PathBuf,
    /// VISE's scripts folder.
    pub scripts: PathBuf,
}

impl Folders {
    /// Reads `runner`'s `vise.ini` and `vise-vfs.ini` (or `plugins\vise-vfs.ini`).
    #[must_use]
    #[expect(clippy::disallowed_methods, reason = "the host: VISE's settings files")]
    pub fn read(runner: &Path) -> Self {
        let scripts = fs::read_to_string(runner.join(VISE_INI))
            .ok()
            .and_then(|t| scripts_dir(&t))
            .unwrap_or_else(|| SCRIPTS.to_owned());
        // the first of the two that is a file is read, even when it sets nothing
        let vfs = [
            runner.join("vise-vfs.ini"),
            runner.join("plugins").join("vise-vfs.ini"),
        ]
        .into_iter()
        .find(|p| p.is_file())
        .filter(|p| fs::metadata(p).is_ok_and(|m| m.len() <= MAX_VFS_INI))
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| vfs_packages_dir(&String::from_utf8_lossy(&b)));
        let packages = vfs.map_or_else(|| runner.join(PACKAGES), |d| runner.join(d));
        Self {
            packages,
            luau_packages: packages_beside(runner, &scripts),
            textures_packages: runner.join(PACKAGES),
            scripts: runner.join(scripts),
        }
    }

    /// Warnings when the parts of VISE read different `packages` folders.
    #[must_use]
    pub fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.luau_packages != self.packages {
            out.push(format!(
                "VISE's Luau reads packages from {} (vise.ini's scripts_dir), vise-vfs from {}: the package goes in vise-vfs's, so its spawn menu script does not run",
                self.luau_packages.display(),
                self.packages.display()
            ));
        }
        if self.textures_packages != self.packages {
            out.push(format!(
                "vise-textures reads packages only from {}, vise-vfs from {} (vise-vfs.ini's packages_dir): the package's textures (.dgtex) do not load",
                self.textures_packages.display(),
                self.packages.display()
            ));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::disallowed_methods,
        reason = "tests write their fixtures to the disk"
    )]
    use super::*;

    #[test]
    fn finds_the_plugins_folder_as_core() {
        let runner = std::env::temp_dir().join(format!("autoport-plugins-{}", std::process::id()));
        fs::remove_dir_all(&runner).ok();
        fs::create_dir_all(&runner).unwrap();
        assert_eq!(plugins(&runner), runner.join("plugins"));
        fs::write(runner.join(VISE_INI), "[vise]\nplugins_dir = mine/asi\n").unwrap();
        assert_eq!(plugins(&runner), runner.join("mine").join("asi"));
        fs::write(runner.join(VISE_INI), "plugins_dir = ../asi\n").unwrap();
        assert_eq!(plugins(&runner), runner.join("plugins"));
        fs::remove_dir_all(&runner).unwrap();
    }

    #[test]
    fn reads_scripts_dir_as_core() {
        assert_eq!(scripts_dir(""), None);
        assert_eq!(
            scripts_dir("\u{feff}scripts_dir = custom/scripts ; c\n").as_deref(),
            Some("custom/scripts")
        );
        assert_eq!(scripts_dir("[luau]\nscripts_dir = x\n"), None);
        assert_eq!(
            scripts_dir("[VISE]\nSCRIPTS_DIR=a\\s\n").as_deref(),
            Some("a\\s")
        );
        // unsafe values are skipped, a bad section voids the file
        assert_eq!(scripts_dir("scripts_dir = ../s\n"), None);
        assert_eq!(scripts_dir("scripts_dir = C:/s\n"), None);
        assert_eq!(scripts_dir("scripts_dir = a\n[other]\n"), None);
        // a quoted value keeps its `#`; core does not unquote scripts_dir
        assert_eq!(
            scripts_dir("scripts_dir = \"a#b\" # c\n").as_deref(),
            Some("\"a#b\"")
        );
    }

    #[test]
    fn packages_beside_scripts() {
        let r = Path::new("/runner");
        assert_eq!(packages_beside(r, "scripts"), r.join("packages"));
        assert_eq!(packages_beside(r, "./scripts"), r.join("packages"));
        assert_eq!(
            packages_beside(r, "custom/scripts/"),
            r.join("custom").join("packages")
        );
        assert_eq!(
            packages_beside(r, "custom\\scripts"),
            r.join("custom").join("packages")
        );
    }

    #[test]
    fn reads_vfs_packages_dir() {
        assert_eq!(
            vfs_packages_dir("packages_dir = mine\n").as_deref(),
            Some("mine")
        );
        assert_eq!(
            vfs_packages_dir("[VFS]\npackages_dir = 'a;b' ; c\n").as_deref(),
            Some("a;b")
        );
        assert_eq!(vfs_packages_dir("[other]\npackages_dir = x\n"), None);
        assert_eq!(vfs_packages_dir("packages_dir = \"\"\n"), None);
    }

    #[test]
    fn folders_and_warnings() {
        let runner = std::env::temp_dir().join(format!("autoport-ini-{}", std::process::id()));
        fs::remove_dir_all(&runner).ok();
        fs::create_dir_all(runner.join("plugins")).unwrap();
        let f = Folders::read(&runner);
        assert_eq!(f.packages, runner.join("packages"));
        assert_eq!(f.scripts, runner.join("scripts"));
        assert_eq!(f.warnings(), Vec::<String>::new());

        fs::write(runner.join("vise.ini"), "scripts_dir = custom/scripts\n").unwrap();
        fs::write(
            runner.join("plugins").join("vise-vfs.ini"),
            "[vfs]\npackages_dir = custom/packages\n",
        )
        .unwrap();
        let f = Folders::read(&runner);
        assert_eq!(f.packages, runner.join("custom").join("packages"));
        assert_eq!(f.luau_packages, f.packages);
        assert_eq!(f.scripts, runner.join("custom").join("scripts"));
        let w = f.warnings();
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("vise-textures"));

        fs::remove_file(runner.join("plugins").join("vise-vfs.ini")).unwrap();
        let w = Folders::read(&runner).warnings();
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("spawn menu"));
        fs::remove_dir_all(&runner).ok();
    }
}
