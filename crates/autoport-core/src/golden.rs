//! The golden output: a pack of each format the loader reads, loaded at two starts over the test
//! game, and everything that comes out (each file of the VISE package by path, size and SHA-256,
//! the package's JSON files, `cars-metadata.json` and the log) checked against the snapshots in
//! `golden/snapshots/`. A refactor that changes any of it fails there.
//!
//! The snapshots are made anew only on purpose: `AUTOPORT_BLESS=1` at build prints them instead
//! of checking them, and CI's `golden-bless` job (run by hand) turns that output into the files.

mod tests;
