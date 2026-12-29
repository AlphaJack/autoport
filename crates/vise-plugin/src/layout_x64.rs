//! The layout of `vise.h` on x64: its offsets hold only with 8-byte pointers.

use std::mem::offset_of;

use super::{HostApiV1, PluginInfoV1, StrView, TargetImageInfoV1};

/// Offsets as the C compiler lays out `vise.h` on x64 (8-byte pointers).
#[test]
fn layout_matches_the_header() {
    assert_eq!(size_of::<StrView>(), 16);
    assert_eq!(offset_of!(HostApiV1, ctx), 8);
    assert_eq!(offset_of!(HostApiV1, log), 16);
    assert_eq!(offset_of!(HostApiV1, unregister_ui), 56);
    assert_eq!(size_of::<HostApiV1>(), 64);
    assert_eq!(offset_of!(PluginInfoV1, name), 8);
    assert_eq!(size_of::<PluginInfoV1>(), 56);
    assert_eq!(offset_of!(TargetImageInfoV1, base_address), 8);
    assert_eq!(size_of::<TargetImageInfoV1>(), 40);
}
