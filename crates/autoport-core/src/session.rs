//! One start, minus the host.
//!
//! Read the packs, rebuild what needs the game, plan, stage the VISE package and say what loaded.
//! Hosts (the VISE plugin, and on Linux the `PengVIn` mod around it) add their log.

use std::collections::BTreeSet;
use std::io;
use std::path::Path;

use crate::cache::Cache;
use crate::files::{Files, Host};
use crate::model::{Component, Pack, Range, Support};
use crate::plan::{self, At, Plan};
use crate::write::addon_list::Addon;
use crate::write::entries;
use crate::write::package::{self, Written};
use crate::write::runtime;

#[derive(Debug)]
pub struct Session {
    pub packs: Vec<Pack>,
    pub plan: Plan,
    /// Lines for the log from reading the packs (`patches.txt` rebuilds).
    pub log: Vec<String>,
    /// Components that loaded, as the host reported them or the package staged them.
    loaded: Vec<At>,
    /// The game's vehicle catalogue and add-on donors; with it, staged add-ons get catalogue rows
    /// ([`package::write`]). Read with the game, over s21's table when s21 cars changed it.
    pub catalogue: Option<crate::write::catalogue::Stock>,
    /// The game's tables with every kept new car, and the vehicle model pool raised
    /// (`copies.rs`).
    pub shared: crate::write::copies::Shared,
    /// Where rebuilt files live; game files several packs change are merged under it.
    cache: std::path::PathBuf,
}

/// Reads the packs in `cars` from `host` (archives unpacked into `cache`), rebuilds `patches.txt`
/// resources when the game folder is known, and plans with the packs in order of their names.
pub fn open(host: &dyn Host, cars: &Path, cache: Cache<'_>, game: Option<&Path>) -> Session {
    let mut packs = crate::load::load_packs(host, cars, cache);
    let mut log = game.map_or_else(Vec::new, |t| {
        crate::load::rebuild_decoded(host, &mut packs, t, cache)
    });
    if let Some(t) = game {
        log.extend(crate::load::mark_tables(host, &mut packs, t));
    }
    let mut plan = plan::plan(&packs);
    // what s21 cars' valet.ini ask as the game runs, for the package's script
    log.extend(crate::write::valet::runtimes(host, &packs, &mut plan));
    // tables two kept cars change: merged, and served with the new cars' shared tables
    let tables = game.map_or_else(crate::write::tables::Merged::default, |t| {
        crate::write::tables::merge(host, &packs, &mut plan, t, cache)
    });
    let mut shared = game.map_or_else(crate::write::copies::Shared::default, |t| {
        crate::write::copies::shared(host, &packs, &plan, t, cache)
    });
    log.extend(shared.log.iter().cloned());
    log.extend(tables.log);
    shared.serve.extend(tables.serve);
    shared.staged.extend(tables.staged);
    // OpenSix Lite tables named by key, which vise-vfs takes as byte ranges only
    let (redirected, lines) =
        crate::write::from_game::redirect_ranges(host, &packs, &plan, &shared.serve);
    log.extend(lines);
    shared.serve.extend(redirected);
    let catalogue = game.and_then(|t| catalogue(host, t, shared.catalogue.clone(), &mut log));
    Session {
        packs,
        plan,
        log,
        loaded: Vec::new(),
        catalogue,
        shared,
        cache: cache.to_path_buf(),
    }
}

/// The package's Luau: the menu as its entry, which first requires the cars' runtime module when
/// there is one.
fn luau(menu: String, module: Option<runtime::Script>) -> package::Luau {
    match module {
        Some(r) => package::Luau {
            entry: format!("{}{menu}", r.require),
            modules: vec![(runtime::PATH.to_owned(), r.text)],
        },
        None => package::Luau {
            entry: menu,
            modules: Vec::new(),
        },
    }
}

/// The game's vehicle catalogue, over `s21` (s21 cars' table) when given; `None`, with a log line,
/// when it does not read (add-ons then get no rows, and s21's table stays as it is).
fn catalogue(
    fs: &dyn Files,
    game: &Path,
    s21: Option<Vec<u8>>,
    log: &mut Vec<String>,
) -> Option<crate::write::catalogue::Stock> {
    let read = crate::write::catalogue::Stock::from_game(fs, game).and_then(|mut stock| {
        if let Some(b) = s21 {
            stock.over(b)?;
        }
        Ok(stock)
    });
    read.map_err(|e| log.push(format!("vehicle catalogue: {e}")))
        .ok()
}

impl Session {
    /// The report: what each pack holds, what loads, every clash.
    #[must_use]
    pub fn report(&self) -> String {
        crate::report::render(&self.packs, &self.plan)
    }

    #[must_use]
    pub fn component(&self, at: At) -> &Component {
        &self.packs[at.pack].components[at.component]
    }

    /// Kept components that change the game's files by byte ranges ([`Session::raw`]), in
    /// load order.
    #[must_use]
    pub fn ranges(&self) -> Vec<At> {
        self.plan
            .kept
            .iter()
            .copied()
            .filter(|&at| {
                let c = self.component(at);
                c.support == Support::Ready
                    && c.built.is_none()
                    && self.plan.raw(at).next().is_some()
            })
            .collect()
    }

    /// The byte ranges of `at`: its cars' ([`crate::ir::Car::raw`]), without those
    /// of the tables merged for several cars.
    #[must_use]
    pub fn raw(&self, at: At) -> Vec<&Range> {
        self.plan.raw(at).collect()
    }

    /// For what [`Session::ranges_in_package`] left out: rebuilds the archive entries each ready
    /// range component not yet loaded changes as loose files, so [`Session::write_package`] stages
    /// them (and [`Session::ranges`] no longer lists them). Lines for the log.
    pub fn stage_ranges(&mut self, host: &dyn Host, game: &Path, cache: Cache<'_>) -> Vec<String> {
        crate::load::rebuild_ranges(host, &mut self.packs, &self.plan, &self.loaded, game, cache)
    }

    /// The byte ranges vise-vfs serves from the package (`write/ranges.rs`): the ranges of each
    /// ready range component that checks out against the game in `game`, and the
    /// shared tables', staged as the package's `ranges/` (kept in
    /// `cache`). A component left out here (a decoded range, a texture pool, a range that does not
    /// check out, past vise-vfs's budget) is for [`Session::stage_ranges`]. Lines for the log.
    #[doc(hidden)]
    pub fn ranges_in_package(
        &mut self,
        host: &dyn Host,
        game: &Path,
        cache: Cache<'_>,
    ) -> Vec<String> {
        use crate::write::ranges;
        let budget_mib = ranges::BUDGET >> crate::text::MIB_SHIFT;
        let mut log = Vec::new();
        let mut entries = Vec::new();
        let mut served = Vec::new();
        let mut lines = Vec::new();
        for at in self.ranges() {
            let raw = self.raw(at);
            if raw.iter().any(|r| !r.raw) {
                continue;
            }
            let Ok(prepared) = crate::write::apply::prepare(host, raw, game, cache) else {
                continue;
            };
            let Ok(got) = ranges::entries(host, game, &prepared.serve) else {
                continue;
            };
            let (id, label) = (&self.packs[at.pack].id, &self.component(at).label);
            if ranges::size(&entries) + ranges::size(&got) > ranges::BUDGET {
                log.push(format!(
                    "{id} / {label}: past vise-vfs's {budget_mib} MiB of byte ranges; rebuilt as files"
                ));
                continue;
            }
            lines.push(format!(
                "{id} / {label}: {} byte ranges in the VISE package ({} already on disk)",
                got.len(),
                prepared.already_on_disk
            ));
            entries.extend(got);
            served.push(at);
        }
        match ranges::entries(host, game, &self.shared.serve) {
            Ok(got) if ranges::size(&entries) + ranges::size(&got) <= ranges::BUDGET => {
                entries.extend(got);
            }
            Ok(_) => log.push(format!(
                "shared tables: not as byte ranges: past vise-vfs's {budget_mib} MiB of them"
            )),
            Err(e) => log.push(format!("shared tables: not as byte ranges: {e}")),
        }
        let (changes, staged) =
            package::made(host, &ranges::files(&entries), &cache.join(ranges::DIR));
        match host.apply(&changes) {
            Ok(_) => {
                self.loaded.extend(served);
                self.shared.staged.extend(staged);
                log.extend(lines);
            }
            // the components are rebuilt as files instead
            Err(e) => log.push(format!("{}: {e}", cache.join(ranges::DIR).display())),
        }
        log
    }

    /// The game files rebuilt whole ([`crate::write::copies::Shared::unsigned`]: `common.rpf` with
    /// the s21 cars' tints) staged in place of their stock file's byte ranges when `check` is the
    /// host turning the game's signature check off (`signature.rs`); else left out. A line for the
    /// log when there are any.
    pub fn unsigned(&mut self, check: &Result<String, crate::signature::Error>) -> Option<String> {
        let files = std::mem::take(&mut self.shared.unsigned);
        if files.is_empty() {
            return None;
        }
        let names: Vec<&str> = files.iter().map(|u| u.file.as_str()).collect();
        let names = names.join(", ");
        let off = match check {
            Ok(off) => off,
            Err(why) => {
                return Some(format!(
                    "{names} rebuilt whole left out (s21 tints with it): signature check: {why}"
                ));
            }
        };
        let shared = &mut self.shared;
        for u in files {
            shared.staged.retain(|s| s.rel != u.staged.rel);
            shared.serve.retain(|s| s.file != u.file);
            shared.staged.push(u.staged);
        }
        Some(format!("{names} rebuilt whole loaded: {off}"))
    }

    /// Writes the VISE package into `packages` (VISE's `packages` folder), or removes it when
    /// nothing is left to stage. `None` when there was nothing to stage and no package to remove.
    /// Models get `.needs` sidecars ([`package::needs`]).
    ///
    /// # Errors
    /// A disk error; the previous package then stays as it was.
    pub fn write_package(
        &mut self,
        host: &dyn Host,
        packages: &Path,
    ) -> io::Result<Option<(usize, Written)>> {
        let cars = package::cars(host, &self.packs, &self.plan);
        let mut files = package::stage(&cars);
        let sidecars = package::needs(&self.packs, &self.plan, &files);
        let (changes, staged) = package::made(host, &sidecars, &self.cache.join(package::NEEDS));
        host.apply(&changes)?;
        files.extend(staged);
        let mut merged = crate::write::overlay::merge(
            host,
            &cars,
            &mut files,
            &self.cache.join(crate::write::overlay::MERGED),
        );
        files.extend(self.shared.staged.iter().cloned());
        let own: BTreeSet<&str> = self.shared.staged.iter().map(|s| s.rel.as_str()).collect();
        let one = entries::one_each(files, &own);
        let files = one.files;
        merged.extend(one.log);
        if files.is_empty() && !host.exists(&packages.join(package::ID)) {
            return Ok(None);
        }
        if let Some(stock) = &mut self.catalogue {
            crate::write::copies::catalogue_inputs(host, &self.packs, &self.plan, stock);
            stock.covered = self.shared.rows.iter().cloned().collect();
        }
        let staged: Vec<At> = self
            .plan
            .kept
            .iter()
            .copied()
            .filter(|&at| package::stages(self.component(at)))
            .collect();
        let before = self.loaded.len();
        self.loaded.extend(staged);
        let menu = crate::write::spawn_menu::script(crate::write::spawn_menu::Cars {
            addons: &self.addons(),
            replaced: &self.replaced(),
        });
        let script = luau(menu, runtime::script(&cars));
        match package::write(
            host,
            packages,
            &files,
            self.catalogue.as_ref(),
            Some(&script),
        ) {
            // nothing of it loads: VISE Manager turned the package off
            Ok(written) if written.disabled => {
                self.loaded.truncate(before);
                Ok(Some((0, written)))
            }
            Ok(written) => {
                let left: usize = written.left_out.iter().map(|l| l.files).sum();
                Ok(Some((files.len() - left, Written { merged, ..written })))
            }
            Err(e) => {
                self.loaded.truncate(before);
                Err(e)
            }
        }
    }

    /// The new models of what loaded, in load order, each once (`0x...` keys, whose name is not
    /// known, left out), with the shown name a car copy gives.
    #[must_use]
    pub fn addons(&self) -> Vec<Addon> {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for at in self.loaded_in_order() {
            let c = self.component(at);
            for id in &c.adds {
                if id.starts_with("0x") || !seen.insert(id.as_str()) {
                    continue;
                }
                let shown = c
                    .copy
                    .as_ref()
                    .filter(|copy| copy.name == *id && !copy.shown.is_empty() && copy.shown != *id)
                    .map(|copy| copy.shown.clone());
                out.push(Addon {
                    id: id.clone(),
                    shown,
                    pack: self.packs[at.pack].id.clone(),
                });
            }
        }
        out
    }

    /// The engine sound each new model of what loaded takes, by its model's name hash, for the
    /// hosts' hook (`crate::sound`), and a line for each. Its donor, in the order of
    /// [`crate::sound::By`]: the car's own `sound`, Valet's `[sound] like` (read through `fs`), the
    /// stock car it is made from or like, or its catalogue rows' donor ([`Session::write_package`]
    /// fills those first).
    #[must_use]
    pub fn sounds(&self, fs: &dyn Files) -> (crate::sound::Table, Vec<String>) {
        let mut cars: Vec<(String, String)> = Vec::new();
        let mut lines = Vec::new();
        let catalogue = self.catalogue.as_ref().map(|s| &s.donors);
        for at in self.loaded_in_order() {
            let c = self.component(at);
            let valet = crate::write::valet::find(fs, c)
                .and_then(Result::ok)
                .and_then(|f| f.valet.sound);
            for car in self.plan.cars(at) {
                let crate::ir::Kind::AddOn { donor } = &car.kind else {
                    continue;
                };
                let id = car.id.as_str();
                if id.starts_with("0x") || cars.iter().any(|(m, _)| m == id) {
                    continue;
                }
                let made = donor.as_deref().or(c.like.as_deref());
                let sources = crate::sound::Sources {
                    car: car.sound.as_deref(),
                    valet: valet.as_deref(),
                    donor: made.or_else(|| catalogue?.get(id).map(String::as_str)),
                };
                if let Some(choice) = sources.choose() {
                    lines.push(choice.line(id));
                    cars.push((id.to_owned(), choice.donor));
                }
            }
        }
        let table = crate::sound::Table::new(cars.iter().map(|(m, d)| (m.as_str(), d.as_str())));
        (table, lines)
    }

    /// The stock cars what loaded replaces, in load order, each once, by the pack that replaces
    /// it (cars left out of their component excepted).
    #[must_use]
    pub fn replaced(&self) -> Vec<Addon> {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for at in self.loaded_in_order() {
            for car in self.plan.cars(at) {
                let crate::ir::Kind::Replace { stock } = &car.kind else {
                    continue;
                };
                if stock.starts_with("0x") || !seen.insert(stock.as_str()) {
                    continue;
                }
                out.push(Addon {
                    id: stock.as_str().to_owned(),
                    shown: None,
                    pack: self.packs[at.pack].id.clone(),
                });
            }
        }
        out
    }

    /// `cars-metadata.json` for what loaded, in load order.
    #[must_use]
    pub fn metadata(&self) -> String {
        let mut cars: Vec<&crate::ir::Car> = Vec::new();
        for at in self.loaded_in_order() {
            let of = self.plan.cars(at);
            // a component's replacements, then what it adds, as its files list them
            let replaces = |c: &&crate::ir::Car| matches!(c.kind, crate::ir::Kind::Replace { .. });
            cars.extend(of.iter().filter(replaces));
            cars.extend(of.iter().filter(|c| !replaces(c)));
        }
        crate::write::metadata::render(&cars)
    }

    /// What loaded, in load order, each once.
    fn loaded_in_order(&self) -> Vec<At> {
        let mut loaded = self.loaded.clone();
        loaded.sort_by_key(|at| self.plan.kept.iter().position(|k| k == at));
        loaded.dedup();
        loaded
    }
}
