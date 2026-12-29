//! The entry points' part on Linux: the work is done by Autoport's `PengVIn` mod before the port
//! calls the plugin, and the mod asks for the textures itself.

use vise_plugin::{Host, HostApiV1, LogLevel};

use crate::write::run::Done;

/// The work when the `PengVIn` mod did not do it: nothing to do it with.
pub(super) fn late() -> Done {
    Done {
        lines: vec![(
            LogLevel::Error,
            "autoport: started without Autoport's PengVIn mod, which does the work on Linux".into(),
        )],
        ..Done::default()
    }
}

/// Nothing: the `PengVIn` mod took the texture names.
pub(super) const fn after(_host: Host<'_>, _raw: *const HostApiV1, _names: &mut Vec<u64>) {}
