//! The code conventions that a test can check. They are parsed from the sources with `syn` in one binary.
//!
//! Every module is test code (`cfg(test)`), its helpers too: a source that does not parse fails the test
//! with its `unwrap`, as a test's own assertion does.

#![expect(
    clippy::disallowed_methods,
    reason = "the conventions read the repository's sources from the disk"
)]

#[cfg(test)]
mod ascii;
#[cfg(test)]
mod badges;
#[cfg(test)]
mod benches;
#[cfg(test)]
mod bindings;
#[cfg(test)]
mod bool_args;
#[cfg(test)]
mod duplicate_enums;
#[cfg(test)]
mod duplicates;
#[cfg(test)]
mod errors;
#[cfg(test)]
mod expects;
#[cfg(test)]
mod game;
#[cfg(test)]
mod hooks;
#[cfg(test)]
mod imports;
#[cfg(test)]
mod ir_only;
#[cfg(test)]
mod keywords;
#[cfg(test)]
mod literals;
#[cfg(test)]
mod log_plumbing;
#[cfg(test)]
mod messages;
#[cfg(test)]
mod names;
#[cfg(test)]
mod paths;
#[cfg(test)]
mod question_marks;
#[cfg(test)]
mod readers;
#[cfg(test)]
mod sans_io;
#[cfg(test)]
mod scaling;
#[cfg(test)]
mod sizes;
#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: what every check shares; plain `pub` trips `unreachable_pub`"
)]
mod support;
#[cfg(test)]
mod swaps;
#[cfg(test)]
mod systems;
