//! The runner folder VISE is installed in, and whether that VISE reads packages.

use std::path::{Path, PathBuf};
use std::{fmt, fs, io};

use autoport_core::write::package;

/// Why VISE in the runner folder is not known to read packages.
#[derive(Debug)]
pub enum Error {
    /// `vise-bundle.json` can't be read.
    Read { file: PathBuf, source: io::Error },
    /// `vise-bundle.json` is not JSON.
    Json {
        file: PathBuf,
        source: serde_json::Error,
    },
    /// This VISE's bundle does not list the feature, or its vise-vfs is older than
    /// [`package::MIN_VISE`].
    NoPackages { version: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { file, source } => write!(f, "{}: {source}", file.display()),
            Self::Json { file, source } => write!(f, "{}: {source}", file.display()),
            Self::NoPackages { version } => {
                let [a, b, c] = package::MIN_VISE;
                write!(
                    f,
                    "VISE {version}: does not read packages; update VISE to {a}.{b}.{c} or later"
                )
            }
        }
    }
}

impl std::error::Error for Error {}

/// The runner folder: the nearest folder above `module` (this plugin's file, which may be a
/// copy under `plugins\.vise-hot\`) that holds `vise_core.dll` or `vise-bundle.json`.
#[must_use]
#[expect(clippy::disallowed_methods, reason = "the host: VISE's runner folder")]
pub fn runner_dir(module: &Path) -> Option<PathBuf> {
    module
        .ancestors()
        .skip(1)
        .find(|d| d.join("vise_core.dll").is_file() || d.join("vise-bundle.json").is_file())
        .map(Path::to_path_buf)
}

autoport_core::names! {
    /// A key of `vise-bundle.json`.
    BundleKey {
        Features = "features",
        Version = "version",
    }
}

/// The feature that says VISE reads packages.
const PACKAGES: &str = "packages";

/// The `vise-bundle.json` features that would name byte ranges in packages and `.needs` sidecars
/// (none does yet; the list is VISE's capability contract, unknown entries ignored).
pub const RANGES_FEATURE: &str = "byte_ranges";
pub const NEEDS_FEATURE: &str = "needs";

/// A VISE that reads packages, from its `vise-bundle.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    pub version: String,
    /// Its vise-vfs serves a package's `ranges/` ([`RANGES_FEATURE`] listed, or a release after
    /// [`package::LAST_RELEASE`]).
    pub ranges: bool,
    /// Its vise-vfs reads `<model>.needs` sidecars ([`NEEDS_FEATURE`], or the same release).
    pub needs: bool,
}

/// Whether VISE in `runner` reads `packages\<id>\`, its version, and whether it serves byte ranges.
///
/// VISE's contract is the
/// `"packages"` entry in `vise-bundle.json`'s `features` (`docs/launcher-integration.md` section
/// 1); vise-vfs reads them from [`package::MIN_VISE`] on, so an older version is refused too.
///
/// # Errors
/// The bundle file is there and does not list the feature or names an older VISE, or cannot be
/// read. Without a bundle file (a VISE built from source) the answer is `Ok(None)`: unknown, go
/// ahead.
#[expect(clippy::disallowed_methods, reason = "the host: VISE's runner folder")]
pub fn reads_packages(runner: &Path) -> Result<Option<Bundle>, Error> {
    let file = runner.join("vise-bundle.json");
    let text = match fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(Error::Read { file, source }),
    };
    let json: serde_json::Value = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(j) => j,
        Err(source) => return Err(Error::Json { file, source }),
    };
    let listed = |feature: &str| {
        json[BundleKey::Features.as_str()]
            .as_array()
            .is_some_and(|f| f.iter().any(|x| x == feature))
    };
    let version = json[BundleKey::Version.as_str()]
        .as_str()
        .unwrap_or("unknown version");
    let newer = package::vise_after_last_release(version) == Some(true);
    if listed(PACKAGES) && package::vise_reads_packages(version) != Some(false) {
        Ok(Some(Bundle {
            version: version.to_owned(),
            ranges: listed(RANGES_FEATURE) || newer,
            needs: listed(NEEDS_FEATURE) || newer,
        }))
    } else {
        Err(Error::NoPackages {
            version: version.to_owned(),
        })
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
    fn finds_the_runner_and_the_feature() {
        let dir = std::env::temp_dir().join(format!("autoport-runner-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        let hot = dir.join("plugins").join(".vise-hot");
        fs::create_dir_all(&hot).unwrap();
        assert_eq!(runner_dir(&hot.join("autoport.asi")), None);
        assert!(matches!(reads_packages(&dir), Ok(None)));

        fs::write(dir.join("vise-bundle.json"), r#"{"version":"0.2.0"}"#).unwrap();
        assert_eq!(runner_dir(&hot.join("autoport.asi")), Some(dir.clone()));
        assert_eq!(
            runner_dir(&dir.join("plugins").join("autoport.asi")),
            Some(dir.clone())
        );
        assert!(
            reads_packages(&dir)
                .unwrap_err()
                .to_string()
                .contains("0.2.0")
        );

        // packages read by Core and Luau, not yet by vise-vfs
        fs::write(
            dir.join("vise-bundle.json"),
            r#"{"version":"0.9.8","features":["packages"]}"#,
        )
        .unwrap();
        assert!(
            reads_packages(&dir)
                .unwrap_err()
                .to_string()
                .contains("1.0.0 or later")
        );
        fs::write(
            dir.join("vise-bundle.json"),
            "\u{feff}{\"version\":\"1.2.0\",\"features\":[\"x\",\"packages\"]}",
        )
        .unwrap();
        let bundle = reads_packages(&dir).unwrap().unwrap();
        assert_eq!((bundle.version.as_str(), bundle.ranges), ("1.2.0", false));
        fs::write(
            dir.join("vise-bundle.json"),
            r#"{"version":"1.2.1","features":["packages"]}"#,
        )
        .unwrap();
        let bundle = reads_packages(&dir).unwrap().unwrap();
        assert!(bundle.ranges && bundle.needs);
        fs::remove_dir_all(&dir).unwrap();
    }
}
