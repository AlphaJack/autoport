//! Made-up `.zip` packs.

use std::io::Write as _;

use crate::error::Fallible;

/// A zip of stored entries, each `(name, data)`.
///
/// Names are written as given (no clean-up), so tests can make bad ones.
///
/// # Errors
/// The zip writer fails.
pub fn zip(files: &[(&[u8], &[u8])]) -> Fallible<Vec<u8>> {
    let mut out = Vec::new();
    let mut zip = rawzip::ZipArchiveWriter::new(&mut out);
    for (name, data) in files {
        let (mut entry, config) = zip
            .new_file(rawzip::path::EntryPath::verbatim(*name))
            .start()?;
        let mut w = config.wrap(&mut entry);
        w.write_all(data)?;
        let (_, descriptor) = w.finish()?;
        entry.finish(descriptor)?;
    }
    zip.finish()?;
    Ok(out)
}
