//! Every core function that reads the input of a load (the host's files, the packs, their cars or
//! the files to stage) is a path of `crates/autoport-core/benches/scaling.rs`, or [`BOUNDED`] or
//! [`UNMEASURED`] says why not. The bench fails a stage that grows faster than its input allows: a
//! function that it leaves out could grow quadratically unseen.

use syn::visit::{self, Visit};

use super::support::{all_sources, is_test, is_test_file};

/// The bench, whose text names each function it measures as `module::function`.
const BENCH: &str = "crates/autoport-core/benches/scaling.rs";
/// The sources of the core, in its crates.
const CORE: [&str; 5] = [
    "crates/autoport-core/src/",
    "crates/autoport-ir/src/",
    "crates/autoport-read/src/",
    "crates/autoport-runtime/src/",
    "crates/autoport-write/src/",
];
/// The items of a slice that is the input of a load: `&[Pack]`, `&[Car]`, `&mut [Staged]`.
const SLICES: [&str; 3] = ["Pack", "Car", "Staged"];
/// The host's files as the core reads them: `&dyn Files`, `&dyn Host`.
const HOSTS: [&str; 2] = ["Files", "Host"];

/// Whether `ty` is an input of a load.
fn input(ty: &syn::Type) -> bool {
    let last_is = |path: &syn::Path, names: &[&str]| {
        path.segments
            .last()
            .is_some_and(|l| names.iter().any(|n| l.ident == n))
    };
    match ty {
        syn::Type::Reference(r) => input(&r.elem),
        syn::Type::Slice(s) => matches!(&*s.elem, syn::Type::Path(p) if last_is(&p.path, &SLICES)),
        syn::Type::TraitObject(t) => t.bounds.iter().any(
            |b| matches!(b, syn::TypeParamBound::Trait(bound) if last_is(&bound.path, &HOSTS)),
        ),
        _ => false,
    }
}

/// The public free functions of one file of the core that take an input of a load, as
/// `module::function`. One public only for the core's other crates (`#[doc(hidden)]`) is the core's own, as
/// `pub(crate)` is.
struct Readers<'a> {
    module: &'a str,
    found: Vec<String>,
}

impl<'ast> Visit<'ast> for Readers<'_> {
    fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) {
        if !is_test(&m.attrs) {
            visit::visit_item_mod(self, m);
        }
    }

    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        let reads = f
            .sig
            .inputs
            .iter()
            .any(|a| matches!(a, syn::FnArg::Typed(t) if input(&t.ty)));
        let hidden = f.attrs.iter().any(|a| {
            a.path().is_ident("doc")
                && matches!(&a.meta, syn::Meta::List(l) if l.tokens.to_string() == "hidden")
        });
        if matches!(f.vis, syn::Visibility::Public(_)) && reads && !hidden {
            self.found.push(format!("{}::{}", self.module, f.sig.ident));
        }
        visit::visit_item_fn(self, f);
    }
}

/// Whether `text` names `name` whole: not as the end of a longer name.
fn names(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        let edge = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        edge(before) && edge(after)
    })
}

#[test]
fn every_load_stage_is_a_bench_path() {
    let sources = all_sources();
    let mut found = Vec::new();
    for (file, text) in &sources {
        if !CORE.iter().any(|c| file.starts_with(c)) || is_test_file(file) {
            continue;
        }
        let module = file.rsplit('/').next().unwrap().trim_end_matches(".rs");
        let mut readers = Readers {
            module,
            found: Vec::new(),
        };
        readers.visit_file(&syn::parse_file(text).unwrap());
        found.extend(readers.found);
    }
    let bench = &sources.iter().find(|(file, _)| file == BENCH).unwrap().1;
    let listed = |n: &str| {
        BOUNDED
            .iter()
            .chain(UNMEASURED)
            .any(|(_, names)| names.contains(&n))
    };
    let missing: Vec<&String> = found
        .iter()
        .filter(|n| !names(bench, n) && !listed(n))
        .collect();
    assert!(
        found.iter().any(|n| n == "plan::plan"),
        "the plan is not found: the scan is broken: {found:?}"
    );
    assert!(
        missing.is_empty(),
        "measure in {BENCH}, or say in BOUNDED or UNMEASURED why not: {missing:?}"
    );
}

#[test]
fn an_input_is_the_hosts_files_or_a_slice_of_what_a_load_reads() {
    let reads = |text: &str| input(&syn::parse_str::<syn::Type>(text).unwrap());
    assert!(reads("&dyn Files") && reads("&dyn crate::files::Host"));
    assert!(reads("&[Pack]") && reads("&mut [Staged]") && reads("&[crate::ir::Car]"));
    assert!(!reads("&[u8]") && !reads("&Path") && !reads("&[&Component]") && !reads("Vec<Pack>"));
    assert!(names("a `package::write`.", "package::write") && !names("write_all", "write"));
}

/// Functions whose input cannot grow in a load, by why.
const BOUNDED: &[(&str, &[&str])] = &[
    (
        "one item: the bytes of a range, a file name of the game, the installer tables of a car folder, an add-on's models or a list read up to its cap",
        &[
            "apply::load",
            "czft::tables",
            "lncar::over_copy",
            "lncar::model_textures",
            "opensix::read_list",
            "opensix::is_lines",
            "game::find_game_file",
            "package::size",
        ],
    ),
    (
        "hands changes to the host as they are, with no walk of its own",
        &["files::apply", "files::write", "log::rotate"],
    ),
];

/// Functions whose input grows, that the bench does not measure yet, by why.
const UNMEASURED: &[(&str, &[&str])] = &[
    (
        "reads or rebuilds the game, which the bench does not build: timed on a real game with `autoport load --timings` over 4, 12 and 36 packs (copies of 4 real ones, from the cache and without), they grow about as n, within n^1.3",
        &[
            "copies::build",
            "from_game::build",
            "load::mark_tables",
            "load::rebuild_decoded",
        ],
    ),
    (
        "reads, rebuilds or edits the game (its archives, tables and executable), which the bench does not build: timed on a real game with `autoport load --timings`",
        &[
            "apply::prepare",
            "copies::catalogue_inputs",
            "copies::shared",
            "ctex::game_pools",
            "from_game::build_car_textures",
            "ir::asset_files",
            "load::rebuild_ranges",
            "overlay::merge",
            "overlay::note",
            "ranges::entries",
            "rebuild::rebuild_patches",
            "rebuild::rebuild_ranges",
            "rebuild::rebuild_redirects",
            "report::refusal",
            "s21cars::build",
            "s21cars::build_lncar_patches",
            "s21cars::stamps",
            "shared::merge",
            "shared::tables",
            "staging::install_merged",
            "tables::merge",
            "vise::tables",
        ],
    ),
    (
        "reads a pack format that the bench does not write yet",
        &[
            "ctex::read_pool_file",
            "dfx2::files",
            "dfx2::read",
            "opensix::read",
            "opensix_pack::models",
            "opensix_pack::read_package",
            "opensix_pack::read_vehicle",
            "patches_txt::read",
            "vrv1::open",
            "vrv1::read",
        ],
    ),
    (
        "reads records of the host, not the packs: VISE's add-on list, the stamps of a cache, the packages in its folder",
        &["addon_list::update", "files::file_stamps", "package::found"],
    ),
    (
        "a whole start: its stages are measured here one by one, the game's with `autoport load --timings`",
        &["session::open"],
    ),
    (
        "the bench's packs ask for no stock textures and give no ranges, so the package makes no sidecars or range files",
        &["package::made", "package::needs"],
    ),
    (
        "lists the plan's kept components for the writers: one pass over the components and their ranges, then a sorted map of them",
        &["session::kept", "session::table_sharers"],
    ),
    (
        "explains one refused component: one walk over the packs per refusal",
        &["report::explain", "report::made_over"],
    ),
];
