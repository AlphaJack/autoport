//! How the cost of each load stage grows with its input: `n` packs, archive entries or changed table
//! bytes, built in memory (no game file), each size [`GROWTH`] times the one before. One run per
//! size counts each stage apart, so a stage that grows faster than `n^1.3` fails by name:
//! - `archive`: the read of a pack archive through the host's files, `unpack::unpack`, with
//!   `unpack::sniff` and `unpack::entries`
//! - `packs`: pack folders read (`load::load_packs`, with `scan::scan_with`, which `scan::scan`
//!   calls, and in it `recipe::car_recipe`, `walk::is_resource` and `walk::is_v_resource`), package
//!   updates paired with their packages (`forge_update::pair`, with `package::check` of each base), turned into the
//!   car IR (`Car::of`), the plan (`plan::plan`), the s21 cars' Valet runtime nodes (`session::valet_runtimes`, with `cars::valet_of`), the staging of the kept components (their cars'
//!   files, `assets::cars`, with `files::files_under` for their packs' scripts, then `package::stage`), their runtime script (`runtime::script`), their
//!   mod shop files (`modshop::files`), their
//!   packs' own scripts (`pack_script::carry`), the VISE package written
//!   through the host (`package::write`, with `package::package`, `package::fit` for VISE's caps
//!   and `changeset::declare` for its add-ons), `cars-metadata.json` (`metadata::render`) and the report (`report::render`)
//! - `ranges`: the plan of packs that change ranges of the game, some of them the same
//! - `table`: a table several cars change, merged (`tables::lay`)
//!
//! A core function that reads the input of a load is named here, or the conventions say why not
//! (`scaling.rs` of the conventions). Counted by callgrind: see `bench_support::callgrind`.

#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: plain `pub` trips `unreachable_pub`"
)]
#[path = "support/shapes.rs"]
mod shapes;

use std::hint::black_box;
use std::path::Path;

use autoport_core::load;
use autoport_core::plan::{self, assets};
use autoport_core::report;
use autoport_core::session;
use autoport_ir::cache::Cache;
use autoport_ir::files::Memory;
use autoport_ir::ir::Car;
use autoport_read::read::cars::CarOf;
use autoport_read::read::unpack;
use autoport_write::write::{metadata, modshop, pack_script, package, runtime, tables};
use bench_support::{ExitCode, Phased, Work, callgrind, phase};

/// The smallest input: small, so each function is judged on its own cost, which shows a quadratic
/// one long before it outweighs the rest of its stage.
const SMALLEST: usize = 64;
/// How much larger each size is than the one before.
const GROWTH: usize = 3;
/// The input sizes, in items.
const SIZES: [usize; 3] = [SMALLEST, SMALLEST * GROWTH, SMALLEST * GROWTH * GROWTH];

/// An archive of `n` entries, unpacked.
fn archive(n: usize) -> Work {
    let host = Memory::new();
    let at = Path::new(shapes::PACKS).join(shapes::ARCHIVE);
    let Some(zip) = shapes::zip(n) else {
        return Box::new(|| None::<()>);
    };
    host.put(&at, zip);
    Box::new(move || {
        phase(|| black_box(unpack::unpack(&host, &at, Cache(Path::new(shapes::CACHE))).ok()))
            .flatten()?;
        Some(())
    })
}

/// `n` pack folders read into cars, planned, staged, written as the VISE package and listed.
fn packs(n: usize) -> Work {
    let host = Memory::new();
    shapes::pack_folders(&host, n);
    Box::new(move || {
        let mut packs = phase(|| {
            black_box(load::load_packs(
                &host,
                Path::new(shapes::PACKS),
                Cache(Path::new(shapes::CACHE)),
            ))
        })?;
        phase(|| load::forge_update::pair(&host, &mut packs))?;
        phase(|| {
            black_box(
                packs
                    .iter()
                    .flat_map(|p| &p.components)
                    .flat_map(Car::of)
                    .collect::<Vec<Car>>(),
            )
        })?;
        let mut plan = phase(|| black_box(plan::plan(&packs)))?;
        phase(|| black_box(session::valet_runtimes(&host, &packs, &mut plan)))?;
        let cars = phase(|| black_box(assets::cars(&host, &packs, &plan)))?;
        let files = phase(|| black_box(package::stage(&cars)))?;
        phase(|| black_box(runtime::script(&cars)))?;
        phase(|| black_box(modshop::files(&cars)))?;
        phase(|| black_box(pack_script::carry(&host, &cars)))?;
        let packages = Path::new(shapes::PACKAGES);
        phase(|| {
            black_box(
                package::write(&host, packages, &files, None, &package::Packs::default()).ok(),
            )
        })
        .flatten()?;
        phase(|| black_box(metadata::render(&plan.listed(&plan.kept))))?;
        phase(|| black_box(report::render(&packs, &plan)))?;
        Some(())
    })
}

/// `n` packs that change ranges of the game, planned.
fn ranges(n: usize) -> Work {
    let packs = shapes::ranged_packs(n);
    Box::new(move || {
        phase(|| black_box(plan::plan(&packs)))?;
        Some(())
    })
}

/// A table that cars change at `n` places each, merged.
fn shared_table(n: usize) -> Work {
    let (stock, writers) = shapes::table(n);
    Box::new(move || {
        phase(|| black_box(tables::lay(&stock, &writers).ok())).flatten()?;
        Some(())
    })
}

const PATHS: &[Phased] = &[
    Phased {
        name: "archive",
        phases: &["read"],
        prepare: archive,
    },
    Phased {
        name: "packs",
        phases: &[
            "read",
            "ir",
            "plan",
            "runtime",
            "stage",
            "cars",
            "script",
            "modshop",
            "pack-scripts",
            "write",
            "metadata",
            "report",
        ],
        prepare: packs,
    },
    Phased {
        name: "ranges",
        phases: &["plan"],
        prepare: ranges,
    },
    Phased {
        name: "table",
        phases: &["write"],
        prepare: shared_table,
    },
];

fn main() -> ExitCode {
    callgrind::main(PATHS, &SIZES)
}
