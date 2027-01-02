//! The scripts packs ship for VISE ([`PackScript`] nodes), run from the VISE package with VISE
//! alone, with the files they load and the props they place.
//!
//! VISE runs one entry per package (`spawn_menu.rs`), and its other `.luau` files are modules
//! (VISE `docs/modding-guide.md`). Each pack script is one, `scripts/lib/autoport_pack_<folder>_<n>.luau`,
//! which the entry runs through [`HELPER`] (`pack_script.luau`) after the cars' runtime module,
//! each on its own. The module is the pack's script with one statement put before its first line
//! (after its `--!` directives), so that its lines keep their numbers:
//! `local vise = require("@/autoport_packs").view("<folder>"); `. Through that view:
//! - a sound path below the pack's `scripts/` folder names the pack's copy,
//!   `@/assets/<folder>/<path>`, where the files go: a package script's plain path names VISE's own
//!   `scripts/` folder (VISE `plugin.cpp`, `resolve_audio_path`);
//! - its `vise.storage` keys are `<folder>/<key>`: the package's modules share one storage file;
//! - its tick and unload handlers run from one of each per pack: VISE takes 8 per script
//!   (`handler_limit`), which the packs share with the entry's own, so at most [`MAX_PACKS`]
//!   packs' scripts run.
//!
//! The props go in `stream/<folder>/addon/`, where vise-vfs registers an add-on `.ztyp` and the
//! models it makes. A pack's plugin (`.asi`) is never carried.

use std::collections::BTreeSet;
use std::io;

use autoport_ir::files::Files;
use autoport_ir::ir::script::PackScript;
use autoport_ir::ir::{Asset, Car, Named};
use autoport_ir::text::{MIB_SHIFT, short_list};
use autoport_ir::vise::Staged;

/// The module every pack script takes its view of VISE from, by name and by path.
const HELPER_MODULE: &str = "autoport_packs";
pub const HELPER: &str = "scripts/lib/autoport_packs.luau";
const BODY: &str = include_str!("pack_script.luau");
/// How a pack script's module name starts.
const MODULE: &str = "autoport_pack_";
/// Where VISE reads a package's modules.
const LIB_DIR: &str = "scripts/lib";
/// Where a package script's `@/assets/...` paths lead.
const ASSETS_DIR: &str = "assets";
/// Where the props go, below `stream/<folder>/`.
const STREAM_DIR: &str = "stream";
const ADDON_DIR: &str = "addon";
/// How a Luau directive line starts (`--!nocheck`): it stays first.
const DIRECTIVE: &str = "--!";
/// A UTF-8 byte order mark, which only the start of a file may hold.
const BOM: char = '\u{feff}';
/// VISE's tick and unload handlers per script (`plugin.cpp`, `handler_limit`).
const HANDLERS: usize = 8;
/// The entry's own tick handlers: the menu's and the runtime module's.
const OWN_HANDLERS: usize = 2;
/// The most packs whose scripts run: one tick and one unload handler each.
pub const MAX_PACKS: usize = HANDLERS - OWN_HANDLERS;
/// VISE's caps on a package's files outside its asset folders, `scripts/` and `assets/` among them
/// (`mod_package.hpp`, `max_package_files`, `max_package_bytes`): past them VISE skips the package.
const CORE_FILES: usize = 2048;
const CORE_BYTES: u64 = 32 << MIB_SHIFT;
/// Room kept there for the package's own files: its manifest and stamp, the entry, its modules.
const RESERVE_FILES: usize = 16;
const RESERVE_BYTES: u64 = 1 << MIB_SHIFT;
/// VISE's largest module by default (`luau_config.hpp`, `default_max_source_bytes`).
const MAX_SOURCE: usize = 1 << MIB_SHIFT;

/// What the package gets for its packs' scripts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Carried {
    /// Its modules, by path in the package, and their text: [`HELPER`] first.
    pub modules: Vec<(String, String)>,
    /// What the entry runs them with, a line; empty when there are none.
    pub require: String,
    /// The files they load and the props they place, by their place in the package.
    pub files: Vec<Staged>,
    /// Lines for the log: what went in, what was left out and why.
    pub log: Vec<String>,
}

/// Why a pack's scripts stay out of the package.
#[derive(Debug)]
enum LeftOut {
    /// A script is no whole file.
    NoFile,
    /// A script does not read.
    Read(io::Error),
    /// A script is no UTF-8 text.
    NotText,
    /// A script, with the statement put before it, is past VISE's largest module.
    TooLong,
    /// As many packs' scripts run already as VISE has handlers for.
    Handlers,
    /// With its files, the package would pass VISE's caps outside its asset folders.
    Caps,
}

impl std::fmt::Display for LeftOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoFile => f.write_str("a script is no whole file"),
            Self::Read(e) => write!(f, "a script does not read: {e}"),
            Self::NotText => f.write_str("a script is no UTF-8 text"),
            Self::TooLong => write!(
                f,
                "a script is past VISE's largest module ({} MiB)",
                MAX_SOURCE >> MIB_SHIFT
            ),
            Self::Handlers => write!(
                f,
                "the scripts of {MAX_PACKS} packs run already, as many as VISE has handlers for in one package ({HANDLERS})"
            ),
            Self::Caps => write!(
                f,
                "with its files the package would pass VISE's cap of {CORE_FILES} files or {} MiB outside its asset folders",
                CORE_BYTES >> MIB_SHIFT
            ),
        }
    }
}

/// A module's name and text.
type Module = (String, String);

/// What is left of VISE's caps for the packs' scripts.
struct Room {
    files: usize,
    bytes: u64,
    packs: usize,
}

impl Room {
    /// Takes room for the pack `node` with its `modules`, or says why there is none.
    fn take(&mut self, node: &PackScript, modules: Vec<Module>) -> Result<Vec<Module>, LeftOut> {
        let files = self.files + modules.len() + node.assets.len();
        let text: u64 = modules.iter().map(|(_, t)| t.len() as u64).sum();
        let bytes = self.bytes + text + node.assets.iter().map(len).sum::<u64>();
        if self.packs >= MAX_PACKS {
            return Err(LeftOut::Handlers);
        }
        if files > CORE_FILES || bytes > CORE_BYTES {
            return Err(LeftOut::Caps);
        }
        *self = Self {
            files,
            bytes,
            packs: self.packs + 1,
        };
        Ok(modules)
    }
}

/// How many bytes `n` takes in the package.
const fn len(n: &Named) -> u64 {
    match &n.asset {
        Asset::File { len, .. } => *len,
        _ => 0,
    }
}

/// The modules, files and log lines for the [`PackScript`] nodes of `cars`, in priority order,
/// each pack's once (by its folder).
#[must_use]
pub fn carry(fs: &dyn Files, cars: &[Car]) -> Carried {
    let mut out = Carried::default();
    let mut seen = BTreeSet::new();
    let mut names = Vec::new();
    let mut room = Room {
        files: RESERVE_FILES,
        bytes: RESERVE_BYTES,
        packs: 0,
    };
    for car in cars {
        let Some(node) = &car.script else {
            continue;
        };
        if !seen.insert(node.folder.as_str()) {
            continue;
        }
        let pack = &car.from.pack;
        match modules(fs, node).and_then(|m| room.take(node, m)) {
            Ok(modules) => {
                out.log.push(carried_line(pack, node));
                for (name, text) in modules {
                    out.modules.push((format!("{LIB_DIR}/{name}.luau"), text));
                    names.push(format!("\"{name}\""));
                }
                out.files.extend(staged(node, pack));
            }
            Err(why) => out
                .log
                .push(format!("{pack}: its VISE script(s) left out; {why}")),
        }
    }
    if !names.is_empty() {
        out.modules.insert(0, (HELPER.to_owned(), BODY.to_owned()));
        out.require = format!(
            "require(\"@/{HELPER_MODULE}\").run({{ {} }})\n",
            names.join(", ")
        );
    }
    out
}

/// What the log says of the scripts of `pack` that went in.
fn carried_line(pack: &str, node: &PackScript) -> String {
    let scripts: Vec<String> = node.scripts.iter().map(|n| n.name.clone()).collect();
    let folder = &node.folder;
    format!(
        "{pack}: {} VISE script(s) run from the package ({}), with {} file(s) they load in {ASSETS_DIR}/{folder}/ and {} prop(s) in {STREAM_DIR}/{folder}/{ADDON_DIR}/",
        scripts.len(),
        short_list(&scripts),
        node.assets.len(),
        node.props.len()
    )
}

/// The modules of `node`'s scripts, in their order: each script with its view of VISE
/// ([`with_view`]).
fn modules(fs: &dyn Files, node: &PackScript) -> Result<Vec<Module>, LeftOut> {
    let mut out = Vec::new();
    for (i, n) in node.scripts.iter().enumerate() {
        let Asset::File { path, .. } = &n.asset else {
            return Err(LeftOut::NoFile);
        };
        let bytes = fs.read(path).map_err(LeftOut::Read)?;
        let text = std::str::from_utf8(&bytes).map_err(|_| LeftOut::NotText)?;
        let module = with_view(text, node);
        if module.len() > MAX_SOURCE {
            return Err(LeftOut::TooLong);
        }
        out.push((format!("{MODULE}{}_{}", node.folder, i + 1), module));
    }
    Ok(out)
}

/// `text`, a script of the pack `node`, with the statement that gives it its view of VISE put
/// before its first line but its directives, on that line.
fn with_view(text: &str, node: &PackScript) -> String {
    let text = text.strip_prefix(BOM).unwrap_or(text);
    let at: usize = (text.split_inclusive('\n'))
        .take_while(|l| l.starts_with(DIRECTIVE))
        .map(str::len)
        .sum();
    format!(
        "{}local vise = require(\"@/{HELPER_MODULE}\").view(\"{}\"); {}",
        &text[..at],
        node.folder,
        &text[at..]
    )
}

/// The files `node`'s scripts load, in `assets/<folder>/`, and its props, in
/// `stream/<folder>/addon/`, in the package of `pack`.
fn staged<'a>(node: &'a PackScript, pack: &'a str) -> impl Iterator<Item = Staged> + 'a {
    let folder = &node.folder;
    let assets =
        (node.assets.iter()).map(move |n| (format!("{ASSETS_DIR}/{folder}/{}", n.name), n));
    let props = (node.props.iter())
        .map(move |n| (format!("{STREAM_DIR}/{folder}/{ADDON_DIR}/{}", n.name), n));
    assets
        .chain(props)
        .filter_map(move |(rel, n)| match &n.asset {
            Asset::File { path, .. } => Some(Staged {
                src: path.clone(),
                rel,
                pack: Some(pack.to_owned()),
            }),
            _ => None,
        })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use autoport_ir::files::Memory;
    use autoport_ir::ir::{Kind, Origin};

    fn file(name: &str, path: &Path) -> Named {
        Named {
            name: name.to_owned(),
            asset: Asset::File {
                path: path.to_path_buf(),
                offset: 0,
                len: 4,
            },
        }
    }

    /// A car of pack `pack` whose pack ships `script` (`<pack>/scripts/dash.luau`), a sound and a
    /// prop, its folder `pack`.
    fn car(host: &Memory, pack: &str, script: &str) -> Car {
        let dir = PathBuf::from(pack);
        let at = dir.join("scripts").join("dash.luau");
        host.put(&at, script.to_owned());
        let mut car = Car::new(
            pack,
            Kind::AddOn { donor: None },
            Origin {
                format: None,
                path: dir.clone(),
                label: pack.to_owned(),
                pack: pack.to_owned(),
            },
        );
        car.script = Some(PackScript {
            folder: pack.to_owned(),
            scripts: vec![file("dash.luau", &at)],
            assets: vec![file("sounds/dash/idle.wav", &dir.join("idle.wav"))],
            props: vec![file("dash.ztyp", &dir.join("dash.ztyp"))],
        });
        car
    }

    /// One pack's script: the helper first, the pack's module with its view after its directive
    /// (its lines where they were), the entry's line, its sound and prop by their place.
    #[test]
    fn a_pack_script_becomes_a_module_with_its_files() {
        let host = Memory::new();
        let cars = [car(&host, "kiki", "\u{feff}--!nocheck\nlocal a = 1\n")];
        let got = carry(&host, &cars);
        assert_eq!(got.modules[0], (HELPER.to_owned(), BODY.to_owned()));
        assert_eq!(
            got.modules[1],
            (
                "scripts/lib/autoport_pack_kiki_1.luau".to_owned(),
                "--!nocheck\nlocal vise = require(\"@/autoport_packs\").view(\"kiki\"); local a = 1\n"
                    .to_owned()
            )
        );
        assert_eq!(
            got.require,
            "require(\"@/autoport_packs\").run({ \"autoport_pack_kiki_1\" })\n"
        );
        let rels: Vec<&str> = got.files.iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(
            rels,
            [
                "assets/kiki/sounds/dash/idle.wav",
                "stream/kiki/addon/dash.ztyp"
            ]
        );
        assert_eq!(
            got.log,
            [
                "kiki: 1 VISE script(s) run from the package (dash.luau), with 1 file(s) they load in assets/kiki/ and 1 prop(s) in stream/kiki/addon/"
            ]
        );
        assert_eq!(HELPER, format!("{LIB_DIR}/{HELPER_MODULE}.luau"));
    }

    /// Past VISE's handlers the next pack's scripts are left out, logged; a pack is carried once;
    /// with no script nothing is.
    #[test]
    fn at_most_as_many_packs_as_handlers() {
        let host = Memory::new();
        let mut cars: Vec<Car> = (0..=MAX_PACKS)
            .map(|n| car(&host, &format!("p{n}"), "local a = 1\n"))
            .collect();
        cars.push(cars[0].clone());
        let got = carry(&host, &cars);
        assert_eq!(got.modules.len(), MAX_PACKS + 1);
        assert_eq!(got.log.len(), MAX_PACKS + 1);
        let last = got.log.last().unwrap();
        assert!(
            last.starts_with(&format!("p{MAX_PACKS}: its VISE script(s) left out; ")),
            "{last}"
        );
        assert_eq!(carry(&host, &[]), Carried::default());
    }

    /// The helper reads the names the writer gives it and wraps what a flat script's paths and
    /// keys reach.
    #[test]
    fn the_helper_views_vise_for_a_pack() {
        for name in [
            "function M.view(folder: string)",
            "function M.run(modules: { string })",
            "\"@/assets/\" .. folder .. \"/\"",
            "engine_bind",
            "play_at",
            "real.on_tick",
            "real.on_unload",
            "storage.keys",
        ] {
            assert!(BODY.contains(name), "{name}");
        }
        assert!(BODY.is_ascii());
    }
}
