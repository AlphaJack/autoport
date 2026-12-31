//! The entry points' part on Linux: the work is done by Autoport's `PengVIn` mod before the port
//! calls the plugin.

use vise_plugin::{HostApiV1, LogLevel};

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

/// No host to refuse on Linux: `PengVIn`'s port is the only one.
pub(super) const fn refused(_host: *const HostApiV1) -> Option<String> {
    None
}

/// No other mods to tell of on Linux.
pub(super) const fn notes() -> Vec<String> {
    Vec::new()
}
