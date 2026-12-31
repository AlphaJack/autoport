//! The runner folder VISE is installed in, and whether that VISE is one Autoport writes for.

use std::path::{Path, PathBuf};
use std::{fmt, fs, io};

use autoport_core::write::package;

/// Why VISE in the runner folder is not one Autoport writes for.
#[derive(Debug)]
pub enum Error {
    /// `vise-bundle.json` can't be read.
    Read { file: PathBuf, source: io::Error },
    /// `vise-bundle.json` is not JSON.
    Json {
        file: PathBuf,
        source: serde_json::Error,
    },
    /// This VISE is older than [`package::MIN_VISE`].
    Old { version: String },
    /// vise-vfs's table merge helper is not beside it: that VISE merges no shared tables.
    NoTableMerge { file: PathBuf },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { file, source } => write!(f, "{}: {source}", file.display()),
            Self::Json { file, source } => write!(f, "{}: {source}", file.display()),
            Self::Old { version } => write!(f, "{}", Old(version)),
            Self::NoTableMerge { file } => {
                let [a, b, c] = package::MIN_VISE;
                write!(
                    f,
                    "{}: not found; without it vise-vfs merges no shared tables and Autoport's cars do not reach the game (install VISE {a}.{b}.{c} or later again, whole)",
                    file.display()
                )
            }
        }
    }
}

impl std::error::Error for Error {}

/// The refusal of a VISE older than [`package::MIN_VISE`], on either host.
#[derive(Debug)]
pub struct Old<'a>(pub &'a str);

impl fmt::Display for Old<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c] = package::MIN_VISE;
        write!(
            f,
            "VISE {}: too old for Autoport; update VISE to {a}.{b}.{c} or later",
            self.0
        )
    }
}

/// The runner folder: the nearest folder above `module` (this plugin's file, which may be a
/// copy under `plugins\.vise-hot\`) that holds `vise_core.dll` or `vise-bundle.json`.
#[must_use]
#[expect(clippy::disallowed_methods, reason = "the host: VISE's runner folder")]
pub fn runner_dir(module: &Path) -> Option<PathBuf> {
    module
        .ancestors()
        .skip(1)
        .find(|d| d.join("vise_core.dll").is_file() || d.join(BUNDLE).is_file())
        .map(Path::to_path_buf)
}

/// VISE's file that names its version.
const BUNDLE: &str = "vise-bundle.json";
/// vise-vfs's helper that merges the packages' shared-table rows, beside `vise-vfs.asi`: without
/// it VISE 1.2.5 skips the merge (`plugin_entry.cpp`, `resolve_table_merge_helper`).
const TABLE_MERGE: &str = "vise_table_merge.dll";
/// VISE's plugins folder in the runner folder, `vise-vfs.asi`'s.
const PLUGINS: &str = "plugins";

/// VISE's `vise-bundle.json`: in `runner`, else in the `mods` folder beside it, where Tequila's mod
/// manager keeps it when VISE runs in its `native` folder.
#[expect(clippy::disallowed_methods, reason = "the host: VISE's runner folder")]
fn bundle_file(runner: &Path) -> PathBuf {
    let own = runner.join(BUNDLE);
    let beside = runner
        .parent()
        .map(|up| up.join("mods").join(BUNDLE))
        .filter(|f| !own.is_file() && f.is_file());
    beside.unwrap_or(own)
}

autoport_core::names! {
    /// A key of `vise-bundle.json`.
    BundleKey {
        Version = "version",
    }
}

/// The version of VISE in `runner`, from its `vise-bundle.json`, when it is [`package::MIN_VISE`]
/// or later (or does not start with three numbers) and has its table merge helper.
///
/// # Errors
/// The bundle file names an older VISE, or cannot be read; or `plugins\vise_table_merge.dll` is
/// missing, as in a VISE older than 1.2.5. Without a bundle file (a VISE built from source) the
/// version is `Ok(None)`: unknown, go ahead.
#[expect(clippy::disallowed_methods, reason = "the host: VISE's runner folder")]
pub fn version(runner: &Path) -> Result<Option<String>, Error> {
    let version = bundle_version(runner)?;
    let helper = runner.join(PLUGINS).join(TABLE_MERGE);
    if helper.is_file() {
        Ok(version)
    } else {
        Err(Error::NoTableMerge { file: helper })
    }
}

/// The version `vise-bundle.json` names, as [`version`] gives it.
#[expect(clippy::disallowed_methods, reason = "the host: VISE's runner folder")]
fn bundle_version(runner: &Path) -> Result<Option<String>, Error> {
    let file = bundle_file(runner);
    let text = match fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(Error::Read { file, source }),
    };
    let json: serde_json::Value = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(j) => j,
        Err(source) => return Err(Error::Json { file, source }),
    };
    let version = json[BundleKey::Version.as_str()]
        .as_str()
        .unwrap_or("of unknown version")
        .to_owned();
    if package::vise_supported(&version) == Some(false) {
        Err(Error::Old { version })
    } else {
        Ok(Some(version))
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
    fn finds_the_runner_and_its_version() {
        let dir = std::env::temp_dir().join(format!("autoport-runner-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        let hot = dir.join("plugins").join(".vise-hot");
        fs::create_dir_all(&hot).unwrap();
        assert_eq!(runner_dir(&hot.join("autoport.asi")), None);
        let helper = dir.join(PLUGINS).join(TABLE_MERGE);
        assert!(
            version(&dir)
                .unwrap_err()
                .to_string()
                .contains("vise_table_merge.dll: not found; ")
        );
        fs::write(&helper, b"MZ").unwrap();
        assert!(matches!(version(&dir), Ok(None)));

        fs::write(dir.join(BUNDLE), r#"{"version":"1.2.4"}"#).unwrap();
        assert_eq!(runner_dir(&hot.join("autoport.asi")), Some(dir.clone()));
        assert_eq!(
            runner_dir(&dir.join("plugins").join("autoport.asi")),
            Some(dir.clone())
        );
        assert!(
            version(&dir)
                .unwrap_err()
                .to_string()
                .contains("1.2.5 or later")
        );
        fs::write(
            dir.join(BUNDLE),
            "\u{feff}{\"version\":\"1.2.5\",\"features\":[\"packages\"]}",
        )
        .unwrap();
        assert_eq!(version(&dir).unwrap().as_deref(), Some("1.2.5"));
        fs::remove_file(&helper).unwrap();
        assert!(matches!(version(&dir), Err(Error::NoTableMerge { .. })));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn finds_the_bundle_beside_tequila_s_native_folder() {
        let dir = std::env::temp_dir().join(format!("autoport-tequila-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        let (native, mods) = (dir.join("native"), dir.join("mods"));
        fs::create_dir_all(native.join(PLUGINS)).unwrap();
        fs::create_dir_all(&mods).unwrap();
        fs::write(native.join("vise_core.dll"), b"").unwrap();
        fs::write(native.join(PLUGINS).join(TABLE_MERGE), b"MZ").unwrap();
        fs::write(mods.join(BUNDLE), r#"{"version":"1.2.5"}"#).unwrap();
        assert_eq!(
            runner_dir(&native.join("plugins").join("autoport.asi")),
            Some(native.clone())
        );
        assert_eq!(version(&native).unwrap().as_deref(), Some("1.2.5"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
