//! One start, minus the host.
//!
//! Read the packs, rebuild what needs the game, plan, stage the VISE package and say what loaded.
//! Hosts (the VISE plugin, and on Linux the `PengVIn` mod around it) add their log.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use crate::plan::{self, At, Plan};
use autoport_ir::cache::Cache;
use autoport_ir::files::{Files, Host};
use autoport_ir::ir::s21::Fragment;
use autoport_ir::ir::{Car, Kind, Range, vise};
use autoport_ir::vise::{Staged, package_ids};
use autoport_read::model::{Component, Pack, Support};
use autoport_read::read::cars::valet_of;
use autoport_read::read::formats::s21;
use autoport_write::write::addon_list::Addon;
use autoport_write::write::engine_sound;
use autoport_write::write::entries;
use autoport_write::write::pack_script::{self, Carried};
use autoport_write::write::package::{self, Written};
use autoport_write::write::runtime;
use autoport_write::write::tables::{self, Sharer};
use autoport_write::write::valet;

mod fold;

use autoport_ir::audio;
use autoport_ir::log;
use autoport_ir::text;
use autoport_ir::vise::NEEDS;
use autoport_ir::vise::OVERRIDES;
use autoport_ir::vise::ranges::BUDGET;
use autoport_ir::vise::ranges::DIR;
use autoport_read::read;
use autoport_runtime::sound;
use autoport_write::write;
use autoport_write::write::shared::Shared;
use fold::Folded;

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
    pub catalogue: Option<write::catalogue::Stock>,
    /// The game's tables with every kept new car, and the vehicle model pool raised
    /// (`copies.rs`).
    pub shared: Shared,
    /// Where rebuilt files live; game files several packs change are merged under it.
    cache: PathBuf,
    /// The game folder, when known.
    game: Option<PathBuf>,
    /// The new models (lowercase) whose engine sound the package's `game_common.dat581.rel`
    /// holds ([`Session::write_package`]): the hosts' hook leaves them alone.
    sounded: BTreeSet<String>,
}

/// The package's path of the game's sound objects, which the game opens by path.
fn sounds_rel() -> String {
    format!("{OVERRIDES}/{}", audio::FILE)
}

/// What [`Session::write_package`] stages, before the packages are written.
struct Staging {
    cars: Vec<Car>,
    files: Vec<Staged>,
    /// Lines for the log of the files merged.
    log: Vec<String>,
    /// The game's sound objects ([`autoport_write::write::audio`]), when read.
    sounds: Option<audio::Settings>,
    /// The cars' byte ranges of `audio.rpf` read as changes to them ([`fold`]).
    folded: Folded,
    /// Each pack's Luau, by its id ([`pack_luau`]).
    scripts: std::collections::BTreeMap<String, package::Luau>,
}

/// `cars` by their pack, in the order of each pack's first car.
fn by_pack(cars: &[Car]) -> Vec<(String, Vec<Car>)> {
    let mut out: Vec<(String, Vec<Car>)> = Vec::new();
    for car in cars {
        match out.iter_mut().find(|(p, _)| *p == car.from.pack) {
            Some((_, cars)) => cars.push(car.clone()),
            None => out.push((car.from.pack.clone(), vec![car.clone()])),
        }
    }
    out
}

/// The kept components whose cars change a table (none built from the game's files), in load
/// order, as the table merge takes them ([`tables::merge`]).
#[must_use]
pub fn table_sharers<'p>(packs: &[Pack], plan: &'p mut Plan) -> Vec<Sharer<'p>> {
    let sharing: Vec<At> = (plan.kept.iter().copied())
        .filter(|&at| {
            packs[at.pack].components[at.component].built.is_none() && plan.raw(at).any(|r| r.table)
        })
        .collect();
    (plan.cars_of_mut(&sharing).into_iter().zip(&sharing))
        .map(|(cars, at)| {
            let pack = &packs[at.pack];
            let c = &pack.components[at.component];
            Sharer {
                label: format!("{} / {}", pack.id, c.label),
                path: c.path.clone(),
                cars,
            }
        })
        .collect()
}

/// Gives the kept s21 cars their Valet runtime nodes and catalogue items.
///
/// Those of `packs` with a `valet.ini` that asks for dents or kept parts get their
/// [`autoport_ir::ir::runtime::Runtime`] node, and those with `[item]` or `[part<n>]` their
/// [`autoport_ir::ir::Car::items`], on the first car of each such component in `plan`. Lines
/// for the log, each `<car>: valet.ini ...`.
pub fn valet_runtimes(fs: &dyn Files, packs: &[Pack], plan: &mut Plan) -> Vec<String> {
    let mut log = Vec::new();
    for at in plan.kept.clone() {
        let c = &packs[at.pack].components[at.component];
        let Some(Ok(found)) = valet_of(fs, c) else {
            continue;
        };
        if let Some(car) = plan.cars_mut(at).first_mut() {
            log.extend(valet::put_runtime(car, &found.valet));
        }
    }
    log
}

/// The kept components of `plan`, in load order, each with its pack's name.
fn kept_in_packs<'p>(packs: &'p [Pack], plan: &Plan) -> Vec<(&'p str, &'p Component)> {
    (plan.kept.iter())
        .map(|at| {
            let pack = &packs[at.pack];
            (pack.id.as_str(), &pack.components[at.component])
        })
        .collect()
}

/// Why the rows of the VISE packages in the packs are left out with no game folder.
const NO_GAME_ROWS: &str = "no game folder: Autoport checks their diffs against the game's entries and merges their rows and stock entries into Autoport's package with the game's tables it reads there";

/// A row for each of the `kept` components (with their pack's name) that is a VISE package in a
/// pack with rows of the shared tables or stock entries: with no game folder they are left out
/// (the scan's note only says they are handed to VISE).
fn nested_without_game(kept: &[(&str, &Component)]) {
    for (pack, c) in kept {
        if c.vise.is_none() {
            continue;
        }
        let _pack = log::pack(pack).entered();
        let _car = log::car(c.format, &c.label).entered();
        tracing::warn!(
            file = %c.path.display(),
            reason = NO_GAME_ROWS,
            "its VISE package's rows of the shared tables and stock entries left out"
        );
    }
}

/// The kept components of `plan`, in load order.
#[must_use]
pub fn kept<'p>(packs: &'p [Pack], plan: &Plan) -> Vec<&'p Component> {
    (plan.kept.iter())
        .map(|at| &packs[at.pack].components[at.component])
        .collect()
}

/// Reads the packs in `cars` from `host` (archives unpacked into `cache`), rebuilds `patches.txt`
/// resources when the game folder is known, and plans with the packs in order of their names.
pub fn open(host: &dyn Host, cars: &Path, cache: Cache<'_>, game: Option<&Path>) -> Session {
    let mut packs = crate::load::load_packs(host, cars, cache);
    // package updates read over the packages they update
    crate::load::forge_update::pair(host, &mut packs);
    // what OASIS's independent cars need of VISE that it has not
    crate::load::independent::left_out(host, &packs);
    let mut log = game.map_or_else(Vec::new, |t| {
        crate::load::rebuild_decoded(host, &mut packs, t, cache)
    });
    if let Some(t) = game {
        log.extend(crate::load::mark_tables(host, &mut packs, t));
    }
    let mut plan = plan::plan(&packs);
    crate::report::log_ranges_left_out(&packs, &plan);
    // what s21 cars' valet.ini ask as the game runs, for the package's script
    log.extend(valet_runtimes(host, &packs, &mut plan));
    // tables two kept cars change: merged, and served with the new cars' shared tables
    let tables = game.map_or_else(tables::Merged::default, |t| {
        tables::merge(host, &mut table_sharers(&packs, &mut plan), t, cache)
    });
    let mut shared = game.map_or_else(Shared::default, |t| {
        crate::load::copies::shared(host, &kept(&packs, &plan), t, cache)
    });
    if game.is_none() {
        nested_without_game(&kept_in_packs(&packs, &plan));
    }
    log.extend(shared.log.iter().cloned());
    log.extend(tables.log);
    shared.serve.extend(tables.serve);
    shared.staged.extend(tables.staged);
    // OpenSix Lite tables named by key, which vise-vfs takes as byte ranges only
    let (redirected, lines) =
        crate::load::from_game::redirect_ranges(host, &kept_in_packs(&packs, &plan), &shared.serve);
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
        game: game.map(Path::to_path_buf),
        sounded: BTreeSet::new(),
    }
}

/// Files Autoport makes for the packages (`made`, by their pack and place), kept in the cache
/// folder `dir` and staged in `files` ([`package::made`]).
fn stage_made(
    host: &dyn Host,
    made: &package::Made,
    dir: &Path,
    files: &mut Vec<Staged>,
) -> io::Result<()> {
    let (changes, staged) = package::made(host, made, dir);
    host.apply(&changes)?;
    files.extend(staged);
    Ok(())
}

/// A pack's Luau: its entry requires the cars' modules there are (`modules`, each by its path in
/// the package), then runs the pack's own scripts when it has any; `None` with none of them.
fn pack_luau(modules: Vec<(&str, runtime::Script)>, own: Carried) -> Option<package::Luau> {
    if modules.is_empty() && own.modules.is_empty() {
        return None;
    }
    let mut out = package::Luau::default();
    for (path, m) in modules {
        out.entry.push_str(&m.require);
        out.modules.push((path.to_owned(), m.text));
    }
    out.entry.push_str(&own.require);
    out.modules.extend(own.modules);
    Some(out)
}

/// The game's vehicle catalogue, over `s21` (s21 cars' table) when given; `None`, with a log line,
/// when it does not read (add-ons then get no rows, and s21's table stays as it is).
fn catalogue(
    fs: &dyn Files,
    game: &Path,
    s21: Option<Vec<u8>>,
    log: &mut Vec<String>,
) -> Option<write::catalogue::Stock> {
    let read = write::catalogue::Stock::from_game(fs, game).and_then(|mut stock| {
        if let Some(b) = s21 {
            stock.over(b)?;
        }
        Ok(stock)
    });
    read.map_err(|e| log.push(format!("vehicle catalogue: {e}")))
        .ok()
}

/// The cars' register fragment staged among `files` (`tables/register.s21reg`), decoded, for the
/// package to add the add-ons' rows to; `None` when none is staged.
///
/// # Errors
/// It does not read, or is not an `S21REG01` file (a damaged cache: Autoport wrote it).
fn staged_register(fs: &dyn Files, files: &[Staged]) -> io::Result<Option<Fragment>> {
    let at = format!("{}/{}", vise::DIR, vise::REGISTER_DATA);
    let Some(f) = files.iter().find(|f| f.rel == at) else {
        return Ok(None);
    };
    let file = fs.read(&f.src)?;
    let fragment =
        s21::fragment(&file).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(Some(fragment))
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

    /// The byte ranges of `at`: its cars' ([`autoport_ir::ir::Car::raw`]), without those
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
        use autoport_write::write::ranges;
        let budget_mib = BUDGET >> text::MIB_SHIFT;
        let mut log = Vec::new();
        // every package's, for vise-vfs's budget over them all, and each package's
        let mut entries = Vec::new();
        let mut by_pack: std::collections::BTreeMap<Option<String>, Vec<ranges::Entry>> =
            std::collections::BTreeMap::new();
        let mut served = Vec::new();
        let mut lines = Vec::new();
        for at in self.ranges() {
            let raw = self.raw(at);
            if raw.iter().any(|r| !r.raw) {
                continue;
            }
            let Ok(prepared) = write::apply::prepare(host, raw, game, cache) else {
                continue;
            };
            let Ok(got) = ranges::entries(host, game, &prepared.serve) else {
                continue;
            };
            let (id, label) = (&self.packs[at.pack].id, &self.component(at).label);
            if ranges::size(&entries) + ranges::size(&got) > BUDGET {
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
            entries.extend(got.iter().cloned());
            by_pack.entry(Some(id.clone())).or_default().extend(got);
            served.push(at);
        }
        match ranges::entries(host, game, &self.shared.serve) {
            Ok(got) if ranges::size(&entries) + ranges::size(&got) <= BUDGET => {
                by_pack.entry(None).or_default().extend(got);
            }
            Ok(_) => log.push(format!(
                "shared tables: not as byte ranges: past vise-vfs's {budget_mib} MiB of them"
            )),
            Err(e) => log.push(format!("shared tables: not as byte ranges: {e}")),
        }
        let made: package::Made = (by_pack.iter())
            .flat_map(|(pack, e)| package::made_for(pack.as_deref(), ranges::files(e)))
            .collect();
        let (changes, staged) = package::made(host, &made, &cache.join(DIR));
        match host.apply(&changes) {
            Ok(_) => {
                self.loaded.extend(served);
                self.shared.staged.extend(staged);
                log.extend(lines);
            }
            // the components are rebuilt as files instead
            Err(e) => log.push(format!("{}: {e}", cache.join(DIR).display())),
        }
        log
    }

    /// The files the package stages, the kept components' cars and the log's lines of merged
    /// files. The game's sound objects are read when the game is known and a car changes them or
    /// is new; a car's whole `game_common.dat581.rel` then goes on it as changes
    /// ([`autoport_read::read::audio::fill`]), and its byte ranges of `audio.rpf` that fall in that
    /// file are read as changes too ([`fold::fold`]), merged by [`Session::stage_sounds`].
    fn stage_files(&self, host: &dyn Host) -> io::Result<Staging> {
        let mut cars = plan::assets::cars(host, &self.packs, &self.plan);
        let sounds = self.game_sounds(host, &cars);
        let rel = sounds_rel();
        let mut log = sounds
            .as_ref()
            .map_or_else(Vec::new, |s| read::audio::fill(host, &mut cars, s, &rel));
        let folded = match (&sounds, self.game.as_deref()) {
            (Some(s), Some(dir)) => {
                let game = fold::Game {
                    dir,
                    cache: Cache(&self.cache),
                };
                fold::fold(host, &cars, s, game)
            }
            _ => Folded::default(),
        };
        let mut files = package::stage(&cars);
        let sidecars = package::needs(&cars, &files);
        stage_made(host, &sidecars, &self.cache.join(NEEDS), &mut files)?;
        log.extend(write::overlay::merge(
            host,
            &cars,
            &mut files,
            &self.cache.join(write::overlay::MERGED),
        ));
        let mut shop = package::Made::new();
        let mut engines = package::Made::new();
        let mut scripts = std::collections::BTreeMap::new();
        for (pack, own) in by_pack(&cars) {
            shop.extend(package::made_for(Some(&pack), write::modshop::files(&own)));
            let mut carried = pack_script::carry(host, &own);
            let taken: u64 = (carried.files.iter())
                .map(|f| package::size(host, f))
                .chain((carried.modules.iter()).map(|(_, t)| text::len_u64(t.len())))
                .sum();
            files.append(&mut carried.files);
            log.append(&mut carried.log);
            let e = engine_sound::engines(host, &own, engine_sound::BUDGET.saturating_sub(taken));
            log.extend(e.log);
            engines.extend(package::made_for(Some(&pack), e.files));
            let modules = [
                (runtime::PATH, runtime::script(&own)),
                (engine_sound::PATH, e.script),
            ];
            let modules = (modules.into_iter())
                .filter_map(|(path, m)| Some((path, m?)))
                .collect();
            if let Some(luau) = pack_luau(modules, carried) {
                scripts.insert(pack, luau);
            }
        }
        let shop_cache = self.cache.join(write::modshop::CACHE);
        stage_made(host, &shop, &shop_cache, &mut files)?;
        let cache = self.cache.join(engine_sound::CACHE);
        stage_made(host, &engines, &cache, &mut files)?;
        files.extend(self.shared.staged.iter().cloned());
        let own: BTreeSet<&str> = self.shared.staged.iter().map(|s| s.rel.as_str()).collect();
        let one = entries::one_each(files, &own);
        log.extend(one.log);
        Ok(Staging {
            cars,
            files: one.files,
            log,
            sounds,
            folded,
            scripts,
        })
    }

    /// The game's sound objects, when the game is known and one of `cars` is new or ships them.
    fn game_sounds(&self, fs: &dyn Files, cars: &[Car]) -> Option<audio::Settings> {
        let dir = self.game.as_deref()?;
        let rel = sounds_rel();
        let wanted = cars.iter().any(|c| {
            matches!(c.kind, Kind::AddOn { .. }) || c.assets.iter().any(|n| n.name == rel)
        });
        if !wanted {
            return None;
        }
        read::audio::stock(fs, dir).ok()
    }

    /// One `game_common.dat581.rel` with the packs' sound objects ([`Car::audio`]) and each new
    /// model's donor's engine sound ([`Session::donors`]), staged in `files`; the models it gives
    /// one are kept ([`Session::sounds`] leaves them out of the hook). The packs' ranges in the file
    /// (`folded`) join it only when it is written without them ([`Folded::laid_in`]); else they
    /// stay in the packs' own packages. Lines for the log, with those of `folded`.
    fn stage_sounds(
        &mut self,
        host: &dyn Host,
        cars: &[Car],
        stock: &audio::Settings,
        files: &mut Vec<Staged>,
        folded: Folded,
    ) -> Vec<String> {
        use autoport_write::write::audio::{Donor, Inputs};
        let labels: Vec<String> = cars.iter().map(|c| c.from.name()).collect();
        let chosen = self.donors(host);
        let donors: Vec<Donor<'_>> = (chosen.iter())
            .map(|(_, model, c)| Donor {
                model,
                donor: &c.donor,
            })
            .collect();
        let bare = folded.sounds(cars, false);
        let laid = folded.laid_in(stock, &fold::sources(&bare, &labels), &donors);
        let sounds = if laid {
            folded.sounds(cars, true)
        } else {
            bare
        };
        let packs = fold::sources(&sounds, &labels);
        let inputs = Inputs {
            stock,
            packs: &packs,
            donors: &donors,
        };
        let dir = self.cache.join(write::overlay::MERGED);
        let written = write::audio::write(host, &dir, inputs);
        let mut log = written.log;
        self.sounded.clear();
        if let Some(src) = written.path {
            self.sounded.extend(written.covered);
            let rel = sounds_rel();
            if files.iter().any(|f| f.rel == rel) {
                log.push(format!(
                    "{rel}: a pack's whole file left out; the merged one is staged in its place"
                ));
            }
            files.retain(|f| f.rel != rel);
            files.push(Staged {
                src,
                rel,
                pack: None,
            });
            log.extend(folded.laid);
            log.extend(folded.hidden);
        } else if !laid {
            log.extend(folded.kept);
        }
        log
    }

    /// Writes the VISE packages into `packages` (VISE's `packages` folder), one per pack and the
    /// shared one, removing Autoport's packages of the start before ([`package::write`]). `None`
    /// when there was nothing to stage and no package to remove. Models get `.needs` sidecars
    /// ([`package::needs`]).
    ///
    /// # Errors
    /// A disk error.
    pub fn write_package(
        &mut self,
        host: &dyn Host,
        packages: &Path,
    ) -> io::Result<Option<(usize, Written)>> {
        let Staging {
            cars,
            mut files,
            log: mut merged,
            sounds,
            folded,
            scripts,
        } = self.stage_files(host)?;
        if files.is_empty() && package::found(host, packages).is_empty() {
            return Ok(None);
        }
        if let Some(stock) = &mut self.catalogue {
            crate::load::copies::catalogue_inputs(host, &kept(&self.packs, &self.plan), stock);
            stock.covered = self.shared.rows.iter().cloned().collect();
            stock.staged = staged_register(host, &files)?;
        }
        let staged: Vec<At> = self
            .plan
            .kept
            .iter()
            .copied()
            .filter(|&at| plan::assets::stages(self.component(at)))
            .collect();
        let before = self.loaded.len();
        self.loaded.extend(staged);
        if let Some(stock) = &sounds {
            merged.extend(self.stage_sounds(host, &cars, stock, &mut files, folded));
        }
        let menu = write::spawn_menu::script(write::spawn_menu::Cars {
            addons: &self.addons(),
            replaced: &self.replaced(),
        });
        let mut order: Vec<String> = Vec::new();
        for at in &self.plan.kept {
            let id = &self.packs[at.pack].id;
            if !order.contains(id) {
                order.push(id.clone());
            }
        }
        let packs = package::Packs {
            order,
            shared: Some(package::Luau {
                entry: menu,
                modules: Vec::new(),
            }),
            scripts,
        };
        match package::write(host, packages, &files, self.catalogue.as_ref(), &packs) {
            Ok(written) => {
                self.unload_disabled(before, &packs.order, &written);
                let left: usize = written.left_out.iter().map(|l| l.files).sum();
                let files = files.len().saturating_sub(left);
                Ok(Some((files, Written { merged, ..written })))
            }
            Err(e) => {
                self.loaded.truncate(before);
                Err(e)
            }
        }
    }

    /// Takes out of what loaded since `before` the components of the packs (`order`, their ids in
    /// load order) whose package VISE Manager turned off ([`Written::disabled`]).
    fn unload_disabled(&mut self, before: usize, order: &[String], written: &Written) {
        let disabled = &written.disabled;
        if disabled.is_empty() {
            return;
        }
        let refs: Vec<&str> = order.iter().map(String::as_str).collect();
        let off: Vec<&str> = (order.iter().zip(package_ids(&refs)))
            .filter(|(_, id)| disabled.contains(id))
            .map(|(pack, _)| pack.as_str())
            .collect();
        let packs = &self.packs;
        let mut i = 0;
        self.loaded.retain(|at| {
            let keep = i < before || !off.contains(&packs[at.pack].id.as_str());
            i += 1;
            keep
        });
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
    /// hosts' hook (`autoport_runtime::sound`), with a row for each (`autoport_ir::log`). Its donor, in the order of
    /// [`autoport_runtime::sound::By`]: the car's own `sound`, Valet's `[sound] like` (read through `fs`), the
    /// stock car it is made from or like, or its catalogue rows' donor ([`Session::write_package`]
    /// fills those first). A model whose engine sound the package's `game_common.dat581.rel`
    /// holds is left out of the hook: it plays by its name with VISE alone.
    #[must_use]
    pub fn sounds(&self, fs: &dyn Files) -> sound::Table {
        let cars = self.donors(fs);
        let file = audio::FILE;
        let in_file = |id: &str| self.sounded.contains(&id.to_ascii_lowercase());
        for (at, id, c) in &cars {
            let _pack = log::pack(&self.packs[at.pack].id).entered();
            let _car = log::car(self.component(*at).format, id).entered();
            if in_file(id.as_str()) {
                tracing::info!("{c}, from {file}");
            } else {
                tracing::info!("{c}");
            }
        }
        let hooked = cars.iter().filter(|(_, id, _)| !in_file(id.as_str()));
        sound::Table::new(hooked.map(|(_, m, c)| (m.as_str(), c.donor.as_str())))
    }

    /// Each new model of what loaded, in load order, once, and the stock car whose engine sound
    /// it takes, in the order of [`autoport_runtime::sound::By`].
    fn donors(&self, fs: &dyn Files) -> Vec<(At, String, sound::Choice)> {
        let mut cars: Vec<(At, String, sound::Choice)> = Vec::new();
        let catalogue = self.catalogue.as_ref().map(|s| &s.donors);
        for at in self.loaded_in_order() {
            let c = self.component(at);
            let valet = valet_of(fs, c)
                .and_then(Result::ok)
                .and_then(|f| f.valet.sound);
            for car in self.plan.cars(at) {
                let Kind::AddOn { donor } = &car.kind else {
                    continue;
                };
                let id = car.id.as_str();
                if id.starts_with("0x") || cars.iter().any(|(_, m, _)| m == id) {
                    continue;
                }
                let made = donor.as_deref().or(c.like.as_deref());
                let sources = sound::Sources {
                    car: car.sound.as_deref(),
                    valet: valet.as_deref(),
                    donor: made.or_else(|| catalogue?.get(id).map(String::as_str)),
                };
                if let Some(choice) = sources.choose() {
                    cars.push((at, id.to_owned(), choice));
                }
            }
        }
        cars
    }

    /// The stock cars what loaded replaces, in load order, each once, by the pack that replaces
    /// it (cars left out of their component excepted).
    #[must_use]
    pub fn replaced(&self) -> Vec<Addon> {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for at in self.loaded_in_order() {
            for car in self.plan.cars(at) {
                let Kind::Replace { stock } = &car.kind else {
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
        write::metadata::render(&self.plan.listed(&self.loaded_in_order()))
    }

    /// What loaded, in load order, each once.
    fn loaded_in_order(&self) -> Vec<At> {
        let mut loaded = self.loaded.clone();
        loaded.sort_by_key(|at| self.plan.kept.iter().position(|k| k == at));
        loaded.dedup();
        loaded
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use autoport_ir::ir::vise_package::Package;
    use autoport_ir::ir::{Format, Origin};
    use autoport_ir::log;
    use autoport_read::read::cars::OriginOf;

    #[test]
    fn a_vise_package_s_rows_with_no_game_are_left_out_with_a_row() {
        let mut c = Component::new(Format::VisePackage, "cars/p/packages/aaa".into(), "aaa");
        let plain = Component::new(Format::VisePackage, "cars/p/packages/bbb".into(), "bbb");
        c.vise = Some(Arc::new(Package {
            id: "aaa".into(),
            load_order: 0,
            car: Car::new("aaa", Kind::Unnamed, Origin::of(&c)),
            diffs: Vec::new(),
            clones: Vec::new(),
            entries: Vec::new(),
        }));
        let rows = log::capture(Arc::new(log::Still));
        nested_without_game(&[("p", &c), ("p", &plain)]);
        let got: Vec<String> = rows.rows().iter().map(log::Row::stamped).collect();
        assert_eq!(
            got,
            [format!(
                "[warn +0.00s] p [VISE package] aaa: cars/p/packages/aaa: its VISE package's rows of the shared tables and stock entries left out; {NO_GAME_ROWS}"
            )]
        );
    }
}
