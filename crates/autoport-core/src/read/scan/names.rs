//! A path's file name and extension, lowercased, as the layouts are recognised by.

use std::path::Path;

pub(super) fn lower_name(p: &Path) -> String {
    p.file_name()
        .map_or_default(|n| n.to_string_lossy().to_lowercase())
}

pub(super) fn ext(p: &Path) -> String {
    p.extension()
        .map_or_default(|e| e.to_string_lossy().to_lowercase())
}
