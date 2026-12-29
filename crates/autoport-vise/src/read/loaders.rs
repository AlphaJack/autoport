//! Other car loaders in the runner folder that would load a car Autoport also stages, so the car
//! would load twice.
//!
//! Each sits in `<runner>\mods\` and finds its packs where its README puts them:
//! Czft's `carloader.dll` in `mods\carloader\` (`<model>.zft`, `new\<car>\`), s21carloader in
//! `mods\<car>\s21car.json` or `mods\<car>.dll`, VODKA-CarPacks in `cars\<pack>\patches.txt`
//! (a folder starting with `_` or `-` is off).

use std::fs;
use std::path::{Path, PathBuf};

use autoport_core::model::{Component, Format};
use autoport_core::read::scan::{CZFT_LOADER, S21_LOADER, VODKA_LOADER};
use autoport_core::session::Session;

/// The kept components another loader in `runner` also loads: a warning for each.
#[must_use]
#[expect(
    clippy::disallowed_methods,
    reason = "the host: other loaders' folders"
)]
pub fn twice(runner: &Path, s: &Session) -> Vec<String> {
    let mods = runner.join("mods");
    let has = |dll: &str| mods.join(dll).is_file();
    let (czft, s21, vodka) = (has(CZFT_LOADER), has(S21_LOADER), has(VODKA_LOADER));
    if !(czft || s21 || vodka) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for &at in &s.plan.kept {
        let c = s.component(at);
        let (loader, found) = match c.format {
            Format::CzftReplace if czft => (CZFT_LOADER, czft_replaced(&mods, c)),
            Format::CzftAddon if czft => (CZFT_LOADER, czft_added(&mods, c)),
            Format::S21 | Format::S21Dll if s21 => (S21_LOADER, s21_car(&mods, c)),
            Format::PatchesTxt if vodka => (VODKA_LOADER, vodka_pack(runner, c)),
            _ => continue,
        };
        if let Some(f) = found {
            out.push(format!(
                "{} / {}: {loader} also loads it from {}: the car loads twice; remove one",
                s.packs[at.pack].id,
                c.label,
                f.display()
            ));
        }
    }
    out
}

#[expect(
    clippy::disallowed_methods,
    reason = "the host: other loaders' folders"
)]
fn czft_replaced(mods: &Path, c: &Component) -> Option<PathBuf> {
    let dir = mods.join("carloader");
    c.replaces
        .iter()
        .flat_map(|m| [format!("{m}.zft"), format!("{m}_hi.zft")])
        .map(|f| dir.join(f))
        .find(|f| f.is_file())
}

#[expect(
    clippy::disallowed_methods,
    reason = "the host: other loaders' folders"
)]
fn czft_added(mods: &Path, c: &Component) -> Option<PathBuf> {
    let car = c.copy.as_ref()?;
    Some(mods.join("carloader").join("new").join(&car.name)).filter(|d| d.is_dir())
}

#[expect(
    clippy::disallowed_methods,
    reason = "the host: other loaders' folders"
)]
fn s21_car(mods: &Path, c: &Component) -> Option<PathBuf> {
    let car = c.adds.first()?;
    [
        mods.join(car).join("s21car.json"),
        mods.join(format!("{car}.dll")),
    ]
    .into_iter()
    .find(|f| f.is_file())
}

/// A pack folder of VODKA-CarPacks whose `patches.txt` is this component's, byte for byte.
#[expect(
    clippy::disallowed_methods,
    reason = "the host: other loaders' folders"
)]
fn vodka_pack(runner: &Path, c: &Component) -> Option<PathBuf> {
    let ours = fs::read(&c.path).ok()?;
    fs::read_dir(runner.join("cars"))
        .ok()?
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            !name.starts_with(['_', '-'])
        })
        .map(|e| e.path().join("patches.txt"))
        .find(|f| fs::read(f).is_ok_and(|t| t == ours))
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::disallowed_methods,
        reason = "tests write their fixtures to the disk"
    )]
    use super::*;
    use autoport_core::plan::Order;
    use autoport_core::session::open;

    #[test]
    fn finds_the_same_car_in_another_loader_s_folder() {
        let root = std::env::temp_dir().join(format!("autoport-loaders-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        let (runner, cars) = (root.join("runner"), root.join("cars"));
        // our copy: a Czft replacement and a patches.txt pack
        let czft = cars.join("charger").join("carloader");
        fs::create_dir_all(&czft).unwrap();
        fs::write(czft.join("buffalo6_hi.zft"), b"RSC8").unwrap();
        let vodka = cars.join("r34");
        fs::create_dir_all(&vodka).unwrap();
        fs::write(
            vodka.join("patches.txt"),
            "levels.rpf\t0x10\t4\tcar\\a.bin\n",
        )
        .unwrap();
        fs::write(vodka.join("a.bin"), b"abcd").unwrap();
        let cache = root.join("cache");
        let s = open(
            &autoport_io::Disk,
            &cars,
            autoport_core::cache::Cache(&cache),
            None,
            |_| Order::default(),
        );

        let mods = runner.join("mods");
        fs::create_dir_all(mods.join("carloader")).unwrap();
        fs::write(mods.join("carloader").join("buffalo6_hi.zft"), b"RSC8").unwrap();
        fs::create_dir_all(runner.join("cars").join("_r34")).unwrap();
        fs::copy(
            vodka.join("patches.txt"),
            runner.join("cars").join("_r34").join("patches.txt"),
        )
        .unwrap();
        // no loader DLL: nothing said
        assert_eq!(twice(&runner, &s), Vec::<String>::new());

        fs::write(mods.join(CZFT_LOADER), b"").unwrap();
        fs::write(mods.join(VODKA_LOADER), b"").unwrap();
        let said = twice(&runner, &s);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("buffalo6_hi.zft"), "{said:?}");

        // the VODKA pack found once turned on (kept only with the title's files, so asked directly)
        let patches = Component::new(Format::PatchesTxt, vodka.join("patches.txt"), "r34");
        assert_eq!(vodka_pack(&runner, &patches), None);
        fs::rename(
            runner.join("cars").join("_r34"),
            runner.join("cars").join("r34"),
        )
        .unwrap();
        assert!(vodka_pack(&runner, &patches).is_some());
        fs::remove_dir_all(&root).unwrap();
    }
}
