//! A pack's own VISE scripts and what they load: a node of the car IR that the VISE package
//! carries (`write/pack_script.rs`), so the scripts run with VISE alone, as they would from VISE's
//! `scripts/` folder.
//!
//! Filled on the first kept car of a pack (`plan/assets.rs`) whose files hold scripts in VISE's
//! flat layout, `scripts/<name>.luau` (the Mercedes A45 S and Ford Mustang GT3 by kiki: engine
//! sounds and an animated dashboard).

use super::Named;

/// A pack's scripts, the files they load by a path below their `scripts/` folder, and the props
/// they place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackScript {
    /// The pack's folder in the package (`stream/<folder>/`): it names the scripts' modules, the
    /// folder of their files under `assets/` and their keys in VISE's storage.
    pub folder: String,
    /// Its scripts, by file name (`kiki_mustang.luau`), in the order they run.
    pub scripts: Vec<Named>,
    /// The files they load by a path below their `scripts/` folder (`sounds/mustang/bas.wav`), by
    /// that path.
    pub assets: Vec<Named>,
    /// The models they place that no car of the pack streams (`mtdb.ztyp` and its `.zdr`s beside
    /// a loose add-on set), by file name.
    pub props: Vec<Named>,
}
