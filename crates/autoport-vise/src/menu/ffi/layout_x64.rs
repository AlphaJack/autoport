//! The layout of `vise_menu_ext_v1` on x64: 8-byte pointers after a 8-byte header.

use std::mem::offset_of;

use super::ExtV1;

#[test]
fn layout_matches_the_header() {
    assert_eq!(offset_of!(ExtV1, register_submenu), 8);
    assert_eq!(offset_of!(ExtV1, is_menu_open), 56);
    assert_eq!(offset_of!(ExtV1, register_int), 64);
    assert_eq!(offset_of!(ExtV1, set_label), 136);
    assert_eq!(offset_of!(ExtV1, run_row), 160);
    assert_eq!(size_of::<ExtV1>(), 176);
}
