//! The harness: one test per format of `FORMATS.md`, each a start of Autoport as the hosts run it
//! (the VISE plugin's `run.rs`, without the host's own files), twice.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sha2::{Digest as _, Sha256};

use crate::session::{self, Session};
use autoport_ir::cache::Cache;
use autoport_ir::files::{Files as _, Memory};
use autoport_ir::game::EXE;
use autoport_ir::log::{self, Row, Still};
use autoport_ir::names::ViseModKey;
use autoport_ir::text;
use autoport_ir::text::filled_lines;
use autoport_testkit::fixture;
use autoport_write::write::package::Written;

mod packs;
mod ranges;
mod s21;

/// Where the packs go, the cache and VISE's `packages` folder, in the host.
pub(super) const CARS: &str = "cars";
const CACHE: &str = "cache";
const PACKAGES: &str = "packages";
/// Starts of Autoport per test: the second one reads its caches and finds the package unchanged.
const STARTS: usize = 2;
/// Package files shown whole, by extension: they are small and say why a hash changed.
const SHOWN: [&str; 5] = ["json", "needs", "like", "tsv", "xml"];
/// The package's record of what it was built from (`write/package.rs`).
const STAMP: &str = ".autoport-stamp";
/// The column of a staged file's source in [`STAMP`]'s lines.
const STAMP_SOURCE: usize = 1;
/// Largest file shown whole.
const SHOWN_MAX: usize = 16 << 10;
/// The lines around one snapshot in the output of a blessing run.
const BEGIN: &str = "@@golden-begin";
const END: &str = "@@golden-end";
/// The crate's version, which each release changes, as the package manifest and the metadata write it.
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// What the snapshots show in place of [`VERSION`].
const VERSION_MARK: &str = "<version>";
/// The program that the metadata's generator names before [`VERSION`].
const GENERATOR: &str = "Autoport";

/// Which test game the packs load over.
#[derive(Clone, Copy)]
pub(super) enum Game {
    /// The car copy game (`fixture::game`): the stock car `fast`, the content list and catalogue.
    Cars,
    /// The s21 game (`fixture::s21_game`): s21build's car list and register, dials, `audio.rpf`.
    S21,
}

/// The packs of one test, written into the host's `cars/` over the test game in the folder given.
type Packs = fn(&Memory, &Path);

macro_rules! golden {
    ($($name:ident: $game:ident, $packs:path;)*) => {$(
        #[test]
        fn $name() {
            check(
                stringify!($name),
                (Game::$game, $packs),
                include_str!(concat!("snapshots/", stringify!($name), ".txt")),
            );
        }
    )*};
}

golden! {
    s21_car: S21, s21::car;
    s21_dll: S21, s21::dll;
    s21_shared_lists: S21, s21::shared_lists;
    s21_shared_grafts: S21, s21::grafts;
    valet: S21, s21::valet;
    s21_ray_tracing: S21, s21::ray_tracing;
    s21_audio_graft: S21, s21::audio_graft;
    s21_untyped_graft: S21, s21::untyped_graft;
    s21_linux_port: S21, s21::linux_port;
    hazey_sound: S21, s21::hazey_sound;
    oasis_independent: S21, s21::independent;
    sound_banks: S21, ranges::sound_banks;
    sound_bank_and_addon: S21, ranges::sound_bank_and_addon;
    sound_and_models: S21, ranges::sound_and_models;
    lncar: Cars, packs::lncar;
    vise_stream: Cars, packs::stream;
    vise_stream_catalogue: Cars, packs::stream_catalogue;
    v_cars_staged: Cars, packs::v_cars_staged;
    loose_addon_set: Cars, packs::addon_set;
    pack_script: Cars, packs::pack_script;
    americasm: Cars, packs::americasm;
    americasm_new_car: Cars, packs::americasm_new_car;
    czft_replace: Cars, packs::czft;
    czft_addon: Cars, packs::czft_addon;
    bikepack: Cars, packs::bikepack;
    opensix_package: Cars, packs::opensix_package;
    vicerpf_addon: Cars, packs::vicerpf_addon;
    vicerpf_replace: Cars, packs::vicerpf_replace;
    vehicle_forge: Cars, packs::forge;
    vehicle_forge_installed: Cars, packs::forge_installed;
    vehicle_workshop: Cars, packs::workshop;
    vehicle_forge_update: Cars, packs::forge_update;
    vehicle_forge_update_alone: Cars, packs::forge_update_alone;
    oasis_replace: Cars, packs::oasis_replace;
    oasis_addon: Cars, packs::oasis_addon;
    vicehook: Cars, packs::vicehook;
    multivia: Cars, packs::multivia;
    recognised_not_loaded: Cars, packs::recognised;
    kagasaki: Cars, ranges::kagasaki;
    autopak: Cars, ranges::autopak;
    hazey_sound_replace: Cars, ranges::hazey_sound_replace;
    xor_delta: Cars, ranges::xor_delta;
    before_after: Cars, ranges::before_after;
    patches_txt: Cars, ranges::patches_txt;
    valoria: Cars, ranges::valoria;
    car_recipe: Cars, ranges::car_recipe;
    opensix_lite: Cars, ranges::opensix_lite;
    opensix_lite_lines: Cars, ranges::opensix_lite_lines;
    opensix_fix: Cars, ranges::opensix_fix;
    vise_package: Cars, ranges::vise_package;
    vise_package_rows: S21, s21::package_rows;
    vise_convert_addon: S21, packs::convert_addon;
    tables_two_cars: Cars, ranges::two_cars;
    mixed: Cars, several;
}

/// Packs of several formats at once, which clash, share tables and fill one package.
fn several(host: &Memory, game: &Path) {
    packs::stream(host, game);
    packs::bikepack(host, game);
    packs::lncar(host, game);
    packs::vicerpf_replace(host, game);
    ranges::kagasaki(host, game);
    ranges::two_cars(host, game);
}

/// The host's `cars/` folder.
pub(super) fn cars() -> PathBuf {
    PathBuf::from(CARS)
}

/// The test game with its executable, in `host`.
fn game(host: &Memory, game: Game) -> PathBuf {
    let dir = match game {
        Game::Cars => fixture::game(host, "game").unwrap(),
        Game::S21 => fixture::s21_game(host, "game").unwrap(),
    };
    host.put(&dir.join(EXE), fixture::exe_file());
    dir
}

/// Checks the output of `packs` over `game` against `want`, or prints it when blessing.
fn check(name: &str, (kind, packs): (Game, Packs), want: &str) {
    let got = snapshot(kind, packs);
    if option_env!("AUTOPORT_BLESS").is_some() {
        bless(name, &got);
        return;
    }
    let want = want.replace('\r', "");
    if got == want {
        return;
    }
    let (now, was): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
    let at = now
        .iter()
        .zip(&was)
        .position(|(n, w)| n != w)
        .unwrap_or_else(|| now.len().min(was.len()));
    panic!(
        "the golden output of `{name}` changed (src/golden/snapshots/{name}.txt), line {}:\n\
         now: {:?}\nwas: {:?}\n\
         A refactor keeps the output as it is. A change meant to alter it regenerates the \
         snapshots: run CI's golden-bless job (gh workflow run ci.yml --ref <branch>).\n\
         The whole output now:\n{got}",
        at + 1,
        now.get(at),
        was.get(at),
    );
}

#[expect(
    clippy::print_stdout,
    reason = "the snapshot, for CI's golden-bless job, which writes it to its file"
)]
fn bless(name: &str, got: &str) {
    println!("\n{BEGIN} {name}\n{got}{END} {name}");
}

/// What `STARTS` starts of Autoport over `packs` in a fresh host give.
fn snapshot(kind: Game, packs: Packs) -> String {
    let host = Memory::new();
    let dir = game(&host, kind);
    packs(&host, &dir);
    let mut out = String::new();
    for n in 1..=STARTS {
        writeln!(out, "# start {n}").unwrap();
        start(&host, &dir, &mut out);
    }
    out
}

/// One start, as the hosts make it, its output appended to `out`: the log as the hosts' rows
/// (`autoport_ir::log`), at a clock that stays at the start.
fn start(host: &Memory, game: &Path, out: &mut String) {
    let rows = log::capture(Arc::new(Still));
    let mut s = session::open(host, &cars(), Cache(Path::new(CACHE)), Some(game));
    let mut log = s.log.clone();
    log.extend(s.ranges_in_package(host, game, Cache(Path::new(CACHE))));
    log.extend(s.stage_ranges(host, game, Cache(Path::new(CACHE))));
    log.extend(filled_lines(&s.report()).map(str::to_owned));
    log.extend(written(s.write_package(host, Path::new(PACKAGES))));
    for a in s.addons() {
        log.push(format!("add-on {} shown {:?} of {}", a.id, a.shown, a.pack));
    }
    for r in s.replaced() {
        log.push(format!("replaced {} by {}", r.id, r.pack));
    }
    // lines the core still returns, as the hosts pass them on
    for line in log {
        tracing::info!("{line}");
    }
    let _sounds = s.sounds(host);
    out.push_str("## log\n");
    for row in rows.rows() {
        out.push_str(&slashes(&Row::stamped(&row)));
        out.push('\n');
    }
    out.push_str("## package\n");
    let mut files = Vec::new();
    walk(host, Path::new(PACKAGES), &mut files);
    for f in &files {
        file(host, f, out);
    }
    out.push_str("## cars-metadata.json\n");
    let metadata = Session::metadata(&s);
    out.push_str(&pretty(&unversioned(metadata.as_bytes())));
    out.push('\n');
}

/// The lines of what `write_package` gave.
fn written(w: io::Result<Option<(usize, Written)>>) -> Vec<String> {
    let w = match w {
        Err(e) => return vec![format!("package: not written: {e}")],
        Ok(None) => return vec!["package: nothing to stage".to_owned()],
        Ok(Some(w)) => w,
    };
    let (files, w) = w;
    let mut lines = vec![format!(
        "package: {files} files in {} packages; unchanged {}, disabled {}, linked {}, copied {}",
        w.packages, w.unchanged, w.disabled, w.linked, w.copied
    )];
    lines.extend(w.merged);
    lines.extend(w.catalogues);
    lines.extend(w.left_out.iter().map(ToString::to_string));
    lines.extend(w.refused);
    lines.extend(w.addons.iter().map(|a| format!("catalogue add-on {a}")));
    lines
}

/// Every file below `dir`, in order.
fn walk(host: &Memory, dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(mut entries) = host.list(dir) else {
        return;
    };
    entries.sort();
    for e in entries {
        if host.is_dir(&e) {
            walk(host, &e, out);
        } else {
            out.push(e);
        }
    }
}

/// A package file's line, and its text when it is one of [`SHOWN`].
fn file(host: &Memory, f: &Path, out: &mut String) {
    let bytes = unversioned(&host.get(f).unwrap_or_default());
    let rel = slashes(&f.display().to_string());
    // what the package was built from: each file's place, size and date, without its source,
    // whose cache folder is named by a hash of the host's path (another on Windows)
    if f.file_name().is_some_and(|n| n == STAMP) {
        writeln!(out, "{rel}").unwrap();
        for line in String::from_utf8_lossy(&bytes).lines() {
            let mut fields: Vec<&str> = line.split('\t').collect();
            if fields.len() > STAMP_SOURCE + 1 {
                fields.remove(STAMP_SOURCE);
            }
            writeln!(out, "    {}", fields.join("\t")).unwrap();
        }
        return;
    }
    let sum = text::hex_text(&Sha256::digest(&bytes));
    writeln!(out, "{rel} {} {sum}", bytes.len()).unwrap();
    let ext = f
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    if ext.is_some_and(|e| SHOWN.contains(&e.as_str())) && bytes.len() <= SHOWN_MAX {
        let text = if f.extension().is_some_and(|e| e == "json") {
            pretty(&bytes)
        } else {
            String::from_utf8_lossy(&bytes).into_owned()
        };
        for line in text.lines() {
            out.push_str("    ");
            out.push_str(line);
            out.push('\n');
        }
    }
}

/// `bytes` with [`VERSION`] as [`VERSION_MARK`] where the manifest (`"version":"X"`) or the metadata's generator
/// (`Autoport X`) writes it, so that a release changes no snapshot. Other text and bytes stay as they are.
fn unversioned(bytes: &[u8]) -> Vec<u8> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return bytes.to_vec();
    };
    let key = ViseModKey::Version.as_str();
    text.replace(
        &format!("\"{key}\":\"{VERSION}\""),
        &format!("\"{key}\":\"{VERSION_MARK}\""),
    )
    .replace(
        &format!("{GENERATOR} {VERSION}"),
        &format!("{GENERATOR} {VERSION_MARK}"),
    )
    .into_bytes()
}

/// JSON laid out a value a line, or the text as it is when it is no JSON.
fn pretty(bytes: &[u8]) -> String {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .and_then(|v| serde_json::to_string_pretty(&v).ok())
        .unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned())
}

/// Paths written with `/` on every OS.
fn slashes(s: &str) -> String {
    s.replace('\\', "/")
}
