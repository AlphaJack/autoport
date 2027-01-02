//! The code conventions that a test can check. They are parsed from the sources with `syn` in one binary.

#![expect(
    clippy::unwrap_used,
    reason = "helpers outside `#[test]` read the sources: a failure fails the test"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "the conventions read the repository's sources from the disk"
)]

mod ascii;
mod badges;
mod benches;
mod bindings;
mod bool_args;
mod duplicate_enums;
mod duplicates;
mod errors;
mod expects;
mod game;
mod hooks;
mod imports;
mod ir_only;
mod keywords;
mod literals;
mod log_plumbing;
mod messages;
mod names;
mod paths;
mod question_marks;
mod readers;
mod sans_io;
mod scaling;
mod sizes;
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: what every check shares; plain `pub` trips `unreachable_pub`"
)]
mod support;
mod swaps;
mod systems;
