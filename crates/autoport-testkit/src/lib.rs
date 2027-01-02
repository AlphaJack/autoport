#![doc = env!("CARGO_PKG_DESCRIPTION")]
//!
//! Only a dev-dependency: it calls the readers and the writers through their public items, as another crate does, so
//! no test helper sits inside the module it tests. What a helper can fail at (writing an archive, compressing) it
//! returns as an error, which the tests unwrap.

// No FFI here.
#![deny(unsafe_code)]

pub mod catalogue;
pub mod dfx2;
pub mod error;
pub mod fixture;
pub mod forge_update;
pub mod gameconfig;
pub mod hzsound;
pub mod lists;
pub mod lncar;
pub mod one_file;
pub mod ranges;
pub mod register;
pub mod s21build;
pub mod shared;
pub mod textures;
pub mod unpack;
pub mod valet_lamps;
pub mod vrv1;
pub mod words;
