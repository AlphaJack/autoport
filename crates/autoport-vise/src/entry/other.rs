//! The entry points' part on Linux: the work is done by Autoport's `PengVIn` mod before the port
//! calls the plugin.

use autoport_runtime::sound::{Error, Lookup};
use vise_plugin::{Host, LogLevel};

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

/// The sound lookup, which the `PengVIn` mod finds before the port calls the plugin: without it,
/// no image to find it in.
pub(super) const fn locate(_host: Host<'_>) -> Result<Lookup, Error> {
    Err(Error::NoImage)
}
