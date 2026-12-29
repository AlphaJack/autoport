//! One start, minus the host.
//!
//! Read the packs, rebuild what needs the title, plan, stage the VISE package and say what loaded.
//! Hosts (the `PengVIn` mod, the VISE plugin) add their settings, log and, where they can,
//! byte-range serving.

use std::io;
use std::path::Path;

use crate::cache::Cache;
use crate::files::{Files, Host};
use crate::model::{Component, Pack, Range, Support};
use crate::plan::{self, At, Order, Plan};
use crate::write::addon_list::Addon;
use crate::write::package::{self, Written};

#[derive(Debug)]
pub struct Session {
    pub packs: Vec<Pack>,
    pub plan: Plan,
    /// Lines for the log from reading the packs (`patches.txt` rebuilds).
    pub log: Vec<String>,
    /// Components that loaded, as the host reported them or the package staged them.
    loaded: Vec<At>,
    /// The title's vehicle catalogue and add-on donors; with it, staged add-ons get catalogue rows
    /// ([`package::write`]). Read with the title, over s21's table when s21 cars changed it.
    pub catalogue: Option<crate::write::catalogue::Stock>,
    /// The title's tables with every kept new car, and the vehicle model pool raised
    /// (`copies.rs`).
    pub shared: crate::write::copies::Shared,
    /// Where rebuilt files live; title files several packs change are merged under it.
    cache: std::path::PathBuf,
}

/// Reads the packs in `cars` from `host` (archives unpacked into `cache`), rebuilds `patches.txt`
/// resources when the title folder is known, and plans with the order `order` gives for the packs
/// found.
pub fn open(
    host: &dyn Host,
    cars: &Path,
    cache: Cache<'_>,
    title: Option<&Path>,
    order: impl FnOnce(&[Pack]) -> Order,
) -> Session {
    let mut packs = crate::load::load_packs(host, cars, cache);
    let mut log = title.map_or_else(Vec::new, |t| {
        crate::load::rebuild_decoded(host, &mut packs, t, cache)
    });
    if let Some(t) = title {
        log.extend(crate::load::mark_tables(host, &mut packs, t));
    }
    let mut plan = plan::plan(&packs, &order(&packs));
    // tables two kept cars change: merged, and served with the new cars' shared tables
    let tables = title.map_or_else(crate::write::tables::Merged::default, |t| {
        crate::write::tables::merge(host, &packs, &mut plan, t, cache)
    });
    let mut shared = title.map_or_else(crate::write::copies::Shared::default, |t| {
        crate::write::copies::shared(host, &packs, &plan, t, cache)
    });
    log.extend(shared.log.iter().cloned());
    log.extend(tables.log);
    shared.serve.extend(tables.serve);
    shared.staged.extend(tables.staged);
    let catalogue = title.and_then(|t| catalogue(host, t, shared.catalogue.clone(), &mut log));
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

/// The title's vehicle catalogue, over `s21` (s21 cars' table) when given; `None`, with a log line,
/// when it does not read (add-ons then get no rows, and s21's table stays as it is).
fn catalogue(
    fs: &dyn Files,
    title: &Path,
    s21: Option<Vec<u8>>,
    log: &mut Vec<String>,
) -> Option<crate::write::catalogue::Stock> {
    let read = crate::write::catalogue::Stock::from_title(fs, title).and_then(|mut stock| {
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

    /// Kept components a host serves as byte ranges of the title's files ([`Session::raw`]), in
    /// priority order.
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

    /// The byte ranges a host serves for `at`: its cars' ([`crate::ir::Car::raw`]), without those
    /// of the tables merged for several cars.
    #[must_use]
    pub fn raw(&self, at: At) -> Vec<&Range> {
        self.plan.raw(at).collect()
    }

    /// For hosts that cannot serve byte ranges: rebuilds the archive entries each ready range
    /// component not yet served changes as loose files, so [`Session::write_package`] stages them
    /// (and [`Session::ranges`] no longer lists them). Lines for the log.
    pub fn stage_ranges(&mut self, host: &dyn Host, title: &Path, cache: Cache<'_>) -> Vec<String> {
        crate::load::rebuild_ranges(
            host,
            &mut self.packs,
            &self.plan,
            &self.loaded,
            title,
            cache,
        )
    }

    /// For a VISE whose vise-vfs serves byte ranges from the package (`write/ranges.rs`): the
    /// ranges of each ready range component that checks out against the title in `title`, and the
    /// shared tables' in title files not staged whole, staged as the package's `ranges/` (kept in
    /// `cache`). A component left out here (a decoded range, a texture pool, a range that does not
    /// check out, past vise-vfs's budget) is for [`Session::stage_ranges`]. Lines for the log.
    #[doc(hidden)]
    pub fn ranges_in_package(
        &mut self,
        host: &dyn Host,
        title: &Path,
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
            let Ok(prepared) = crate::write::apply::prepare(host, raw, title, cache) else {
                continue;
            };
            let Ok(got) = ranges::entries(host, title, &prepared.serve) else {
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
        let whole: Vec<&str> = self
            .shared
            .staged
            .iter()
            .filter_map(|s| crate::write::copies::whole_file(&s.rel))
            .collect();
        let shared: Vec<_> = self
            .shared
            .serve
            .iter()
            .filter(|s| !whole.iter().any(|w| w.eq_ignore_ascii_case(&s.file)))
            .cloned()
            .collect();
        match ranges::entries(host, title, &shared) {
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

    /// For hosts without vise-vfs: the changed tables new cars share, as byte ranges of the title's
    /// files. Tables that could not be put in their stock room are not among them (the log says
    /// which); the VISE package has them all.
    #[must_use]
    #[doc(hidden)]
    pub fn shared_ranges(&self) -> &[crate::write::apply::Serve] {
        &self.shared.serve
    }

    /// The title files rebuilt whole ([`crate::write::copies::Shared::unsigned`]: `common.rpf` with
    /// the s21 cars' tints) staged and served in place of their stock file's byte ranges when
    /// `check` is the host turning the title's signature check off (`signature.rs`); else left
    /// out. A line for the log when there are any.
    pub fn unsigned(
        &mut self,
        fs: &dyn Files,
        check: &Result<String, crate::signature::Error>,
    ) -> Option<String> {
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
            let bytes = match fs.read(&u.staged.src) {
                Ok(b) => b,
                Err(e) => return Some(format!("{}: {e}", u.staged.src.display())),
            };
            shared.staged.retain(|s| s.rel != u.staged.rel);
            shared.serve.retain(|s| s.file != u.file);
            shared.serve.push(crate::write::apply::Serve {
                file: u.file,
                offset: 0,
                bytes,
            });
            shared.staged.push(u.staged);
        }
        Some(format!("{names} rebuilt whole loaded: {off}"))
    }

    /// The host serves `at`'s ranges.
    pub fn served(&mut self, at: At) {
        self.loaded.push(at);
    }

    /// Writes the VISE package into `packages` (VISE's `packages` folder), or removes it when
    /// nothing is left to stage. `None` when there was nothing to stage and no package to remove.
    /// With `needs` (a VISE whose vise-vfs reads them), models get `.needs` sidecars
    /// ([`package::needs`]) in place of [`Session::texture_requests`].
    ///
    /// # Errors
    /// A disk error; the previous package then stays as it was.
    pub fn write_package(
        &mut self,
        host: &dyn Host,
        packages: &Path,
        needs: bool,
    ) -> io::Result<Option<(usize, Written)>> {
        let cars = package::cars(host, &self.packs, &self.plan);
        let mut files = package::stage(&cars);
        let sidecars = if needs {
            package::needs(&self.packs, &self.plan, &files)
        } else {
            std::collections::BTreeMap::new()
        };
        let (changes, staged) = package::made(host, &sidecars, &self.cache.join(package::NEEDS));
        host.apply(&changes)?;
        files.extend(staged);
        let merged = crate::write::overlay::merge(
            host,
            &cars,
            &mut files,
            &self.cache.join(crate::write::overlay::MERGED),
        );
        files.extend(self.shared.staged.iter().cloned());
        if files.is_empty() && !host.exists(&packages.join(package::ID)) {
            return Ok(None);
        }
        if let Some(stock) = &mut self.catalogue {
            crate::write::copies::catalogue_inputs(host, &self.packs, &self.plan, stock);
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
        let script = crate::write::spawn_menu::script(&self.addons());
        match package::write(
            host,
            packages,
            &files,
            self.catalogue.as_ref(),
            script.as_deref(),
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

    /// Stock texture names the kept components need asked for (`streamer.rs`), each once.
    #[must_use]
    pub fn texture_requests(&self) -> Vec<u64> {
        let mut names = Vec::new();
        for &at in &self.plan.kept {
            for &n in &self.component(at).requests {
                if !names.contains(&n) {
                    names.push(n);
                }
            }
        }
        if names.len() > crate::streamer::MAX_NAMES {
            names.clear();
        }
        names
    }

    /// The new models of what loaded, in priority order, each once (`0x...` keys, whose name
    /// is not known, and hidden ones left out), with the shown name a car copy gives.
    #[must_use]
    pub fn addons(&self) -> Vec<Addon> {
        let mut seen = std::collections::BTreeSet::new();
        let mut out = Vec::new();
        for at in self.loaded_in_order() {
            if self.plan.hidden.contains(&at) {
                continue;
            }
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

    /// `cars-metadata.json` for what loaded, in priority order.
    #[must_use]
    pub fn metadata(&self) -> String {
        crate::write::metadata::render(&self.packs, &self.loaded_in_order())
    }

    /// What loaded, in priority order, each once.
    fn loaded_in_order(&self) -> Vec<At> {
        let mut loaded = self.loaded.clone();
        loaded.sort_by_key(|at| self.plan.kept.iter().position(|k| k == at));
        loaded.dedup();
        loaded
    }
}
