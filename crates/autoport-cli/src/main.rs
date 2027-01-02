// No FFI here, unlike the host crates.
#![deny(unsafe_code)]
#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command line tool: its reports and errors are its output"
)]

#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(super)`: the workspace warns of `unreachable_pub`"
)]
mod convert;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use autoport_core::{
    load::{self, copies},
    load_packs,
    plan::{self, assets},
    rebuild_decoded, report, session,
};
use autoport_io::Disk;
use autoport_ir::{CACHE_DIR, cache::Cache};
use autoport_read::model::{Pack, Support};
use autoport_write::{
    write::apply,
    write::package,
    write::{overlay, tables},
};
use clap::{Args, Parser, Subcommand};
use mimalloc::MiMalloc;

/// Loads VI car packs (dry run), or converts V car models.
#[derive(Debug, Parser)]
#[command(name = "autoport", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Prints what a folder of car packs would load (dry run).
    #[command(arg_required_else_help = true)]
    Load(RunArgs),
    /// Writes V car models over a stock VI car: a replacement or an add-on.
    #[command(arg_required_else_help = true)]
    Convert(convert::ConvertArgs),
}

/// What a folder of car packs would load.
#[derive(Debug, Args)]
struct RunArgs {
    /// The folder of car packs (the mod's `cars` folder).
    #[arg(long = "cars-folder")]
    dir: PathBuf,
    /// The game's folder: check every loadable range against its files.
    #[arg(long)]
    game_folder: Option<PathBuf>,
    /// Write the VISE package into this folder.
    #[arg(long = "output-folder")]
    package: Option<PathBuf>,
    /// Rebuild archive entries as files, as on hosts without byte ranges (with `--game-folder`).
    #[arg(long = "as-files")]
    files: bool,
    #[command(flatten)]
    print: Print,
}

/// What `load` prints besides its report.
#[derive(Debug, Args)]
struct Print {
    /// Print the game ranges the loading packs change, one `file offset length` per line.
    #[arg(long = "print-ranges")]
    ranges: bool,
    /// Print what each raw range hits in the game's archives (needs `--game-folder`).
    #[arg(long = "print-map")]
    map: bool,
    /// Print to stderr how long each stage of the load took.
    #[arg(long)]
    timings: bool,
}

/// mimalloc in place of the system allocator, also in the statically linked release builds.
#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Convert(args) => convert::run(&args),
        Command::Load(args) => run(args),
    }
}

#[expect(clippy::too_many_lines, reason = "one pass over the options, in order")]
fn run(args: RunArgs) -> ExitCode {
    let RunArgs {
        dir,
        game_folder: game,
        package: packages,
        files,
        print:
            Print {
                ranges: list_ranges,
                map,
                timings,
            },
    } = args;
    let mut clock = timings.then(Instant::now);
    let mut packs = load_packs(&Disk, &dir, Cache(&dir.join(CACHE_DIR)));
    // package updates read over the packages they update, as the session does
    load::forge_update::pair(&Disk, &mut packs);
    lap(clock.as_mut(), "read");
    if let Some(game) = &game {
        for line in rebuild_decoded(&Disk, &mut packs, game, Cache(&dir.join(CACHE_DIR))) {
            println!("{line}");
        }
        for line in load::mark_tables(&Disk, &mut packs, game) {
            println!("{line}");
        }
        lap(clock.as_mut(), "rebuild");
    }
    let mut plan = plan::plan(&packs);
    lap(clock.as_mut(), "plan");
    // tables two kept cars change: merged (`tables.rs`), as the session does
    let tables = game.as_ref().map_or_default(|t| {
        tables::merge(
            &Disk,
            &mut session::table_sharers(&packs, &mut plan),
            t,
            Cache(&dir.join(CACHE_DIR)),
        )
    });
    lap(clock.as_mut(), "tables");
    if let Some(game) = &game {
        // as on hosts without byte ranges: archive entries rebuilt as files, after the plan as in
        // the VISE plugin, so merged tables are not rebuilt with each car
        if files {
            for line in load::rebuild_ranges(
                &Disk,
                &mut packs,
                &plan,
                &[],
                game,
                Cache(&dir.join(CACHE_DIR)),
            ) {
                println!("{line}");
            }
            lap(clock.as_mut(), "rebuild as files");
        }
    }
    if list_ranges {
        // `file<TAB>offset<TAB>length` of every raw range that would load: what a check reads.
        for &at in &plan.kept {
            if packs[at.pack].components[at.component].support == Support::Ready {
                for r in plan.raw(at).filter(|r| r.raw) {
                    println!("{}\t{}\t{}", r.file, r.offset, r.len);
                }
            }
        }
        return ExitCode::SUCCESS;
    }
    if map {
        let Some(game) = &game else {
            eprintln!("--print-map needs --game-folder");
            return ExitCode::from(2);
        };
        return map_ranges(&packs, &plan, game);
    }
    print!("{}", report::render(&packs, &plan));
    if game.is_none()
        && plan
            .clashes
            .iter()
            .any(|c| matches!(c.why, plan::Why::Bytes { .. }))
    {
        // which ranges fall in a table two cars may share is known only from the game's archives
        println!(
            "clashes on bytes: without --game-folder, two cars changing one table count as a clash; with it, they share the table"
        );
    }
    lap(clock.as_mut(), "report");
    // the new cars' shared tables and the vehicle pool (`copies.rs`)
    let mut shared = game.as_ref().map_or_default(|t| {
        copies::shared(
            &Disk,
            &session::kept(&packs, &plan),
            t,
            Cache(&dir.join(CACHE_DIR)),
        )
    });
    lap(clock.as_mut(), "shared tables");
    for line in shared.log.iter().chain(&tables.log) {
        println!("{line}");
    }
    shared.serve.extend(tables.serve);
    shared.staged.extend(tables.staged);
    if !shared.serve.is_empty() {
        println!(
            "shared tables as byte ranges (hosts without vise-vfs): {}",
            shared
                .serve
                .iter()
                .map(|s| format!("{} 0x{:x} +{}", s.file, s.offset, s.bytes.len()))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if let Some(packages) = packages {
        let cars = assets::cars(&Disk, &packs, &plan);
        let mut files = package::stage(&cars);
        let merged = dir.join(CACHE_DIR).join(overlay::MERGED);
        for line in overlay::merge(&Disk, &cars, &mut files, &merged) {
            println!("{line}");
        }
        files.extend(shared.staged);
        let written = package::write(&Disk, &packages, &files, None, None);
        lap(clock.as_mut(), "package");
        let w = match written {
            Ok(w) => w,
            Err(e) => {
                eprintln!("package: {e}");
                return ExitCode::FAILURE;
            }
        };
        for l in &w.left_out {
            println!("{l}");
        }
        if w.disabled {
            println!(
                "\nVISE package: turned off in VISE Manager ({}), not written",
                packages.join(package::DISABLED).join(package::ID).display()
            );
        } else if w.unchanged {
            println!(
                "\nVISE package: {} files in {} (unchanged)",
                files.len(),
                packages.join(package::ID).display()
            );
        } else {
            println!(
                "\nVISE package: {} files in {} ({} hard links, {} copies){}",
                files.len(),
                packages.join(package::ID).display(),
                w.linked,
                w.copied,
                package::spread(w.packages)
            );
        }
        if let Some(why) = &w.link_error {
            eprintln!(
                "VISE package: {} files copied ({} MiB); hard-linking failed: {why}",
                w.copied,
                w.copied_bytes >> autoport_ir::text::MIB_SHIFT
            );
        }
    }
    let Some(game) = game else {
        return ExitCode::SUCCESS;
    };
    println!("\n{}: checking the packs against this game", game.display());
    let mut failed = false;
    for at in &plan.kept {
        let c = &packs[at.pack].components[at.component];
        if c.support != Support::Ready || c.built.is_some() {
            continue;
        }
        match apply::prepare(&Disk, plan.raw(*at), &game, Cache(&dir.join(CACHE_DIR))) {
            Ok(p) => println!(
                "  {} / {}: {} ranges to serve, {} already on disk",
                packs[at.pack].id,
                c.label,
                p.serve.len(),
                p.already_on_disk
            ),
            Err(e) => {
                failed = true;
                let e = report::explain(&Disk, e, &packs, at.pack, c);
                println!("  {} / {}: {e}", packs[at.pack].id, c.label);
            }
        }
    }
    lap(clock.as_mut(), "check");
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// With `--timings`, prints to stderr how long `stage` took since `since`, and starts the next
/// stage's clock.
fn lap(since: Option<&mut Instant>, stage: &str) {
    if let Some(at) = since {
        eprintln!("timing: {stage}: {} ms", at.elapsed().as_millis());
        *at = Instant::now();
    }
}

fn map_ranges(packs: &[Pack], plan: &plan::Plan, game: &Path) -> ExitCode {
    use autoport_ir::game::{Archives, Hit};
    let mut archives = match Archives::open(&Disk, game) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    println!(
        "pack\tcomponent\tfile\toffset\tlen\thit\tentry\tty\tat\tstored\tsize\tchunks\tcipher\tend_in_same"
    );
    for &at in &plan.kept {
        let (pack, c) = (&packs[at.pack], &packs[at.pack].components[at.component]);
        if c.support != Support::Ready || c.built.is_some() {
            continue;
        }
        for r in plan.raw(at).filter(|r| r.raw) {
            let head = format!(
                "{}\t{}\t{}\t{}\t{}",
                pack.id, c.label, r.file, r.offset, r.len
            );
            let last = archives.hit(&r.file, r.end() - 1);
            match archives.hit(&r.file, r.offset) {
                Ok(Hit::Entry {
                    archive,
                    entry: e,
                    start,
                }) => {
                    let same = matches!(&last, Ok(Hit::Entry { entry: l, start: s2, .. }) if l.name == e.name && *s2 == start);
                    println!(
                        "{head}\tentry\t{}/{:016x}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{same}",
                        archives.label(archive),
                        e.name,
                        e.ty,
                        r.offset - start,
                        e.stored,
                        e.size,
                        e.chunks.len(),
                        e.cipher.is_some()
                    );
                }
                Ok(Hit::Index { archive }) => {
                    println!("{head}\tindex\t{}", archives.label(archive));
                }
                Err(e) => println!("{head}\terror\t{e}"),
            }
        }
    }
    ExitCode::SUCCESS
}
