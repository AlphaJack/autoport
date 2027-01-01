//! vicerpf's data files and `car copy`, from vicerpf 0.16.0 (<https://github.com/0x000NULL/vicerpf>,
//! `ffb9495`, MIT; src/ is a binary there, so its files are copied here). Kept as upstream wrote them,
//! so updates stay a plain diff. Autoport's changes:
//!
//! - `pso.rs`, `pso/`, `psin.rs`, `texttable.rs`: unchanged, but for the tests that read a whole game
//!   (`crate::tests::game()`, all but one `#[ignore]`d upstream): left out. Autoport runs its own on
//!   the title's tables (`autoport-core`, `title` tests). pso.rs: `added` (below); `walk_struct`
//!   finds a member's room in its sorted offsets.
//! - `patch.rs`: `apply_text` takes the patch's text (`apply` still reads a file); RBF0 files are
//!   refused (vicerpf's rbf.rs is not here); notes are not printed; the SHA-256 is computed only where
//!   it is checked or named. A run of changes that only add items to arrays named by plain paths
//!   (`fast_adds`) is applied by pso.rs's `added`, without the entry as XML, to the same bytes
//!   (`apply_text_engine` takes the engine's way alone).
//! - `newcar.rs`: without `Game`, `copy`, `start` and the folder writing, which read and write
//!   through vicerpf's CLI context (Autoport reads the title itself: `autoport-core`, `carcopy`),
//!   and their tests; `stock_cars` and `taken_in` are `Game::cars` and part of `Game::check_new`
//!   on bytes; `CLASSES`, `OTHER_FILES`, `first_class`, `named_in`,
//!   `xml`, `put` and the handling table's `HANDLINGS`, `HANDLING_NAME`, `HANDLING_RECORDS` are public.
//! - So that no module calls its parent's functions (`cargo acyclic`): pso.rs's `rd`, `member` and `checksum` are in
//!   `pso/raw.rs`; newcar.rs's XML readers (`xml`, `items`, `car_record`, `named_in` and the like) in `newcar/doc.rs`;
//!   patch.rs's `same` in pso.rs; the test helpers that call up are `cfg(test)` only.
//! - `lang.rs`: only `tables`, on entries the caller reads.
//! - newcar.rs: `safe` and `device` are from vicerpf's main.rs.
//! - `write.rs`: the few functions of vicerpf-core 0.16.0's write.rs these use; `convert.rs`: one
//!   function of vicerpf's file of that name; `modpack.rs`: `sized` (from a later vicerpf),
//!   `resource_file`, and `virt_of` and `cut` from vicerpf d7a5132 (`cut` checks PSO regions only:
//!   the readers of clips, textures and models are not here). `pso/resource.rs`: `cut_region` is
//!   built outside tests too.
//!
//! Test scratch files go to the workspace's `target/`.

pub mod convert;
pub mod lang;
pub mod newcar;
pub mod modpack;
pub mod patch;
pub mod psin;
pub mod pso;
pub mod texttable;
pub mod write;

/// Where tests write their files (Autoport: not the system's temporary folder).
#[cfg(test)]
pub(crate) fn scratch() -> std::path::PathBuf {
    let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/vicerpf-cars-tests");
    std::fs::create_dir_all(&d).unwrap();
    d
}
