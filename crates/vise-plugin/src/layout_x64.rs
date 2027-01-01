//! The layout of `vise.h` on x64: its offsets hold only with 8-byte pointers.
//!
//! The same numbers are in `abi/vise_abi.c`, which CI's `vise-abi` job compiles against `vise.h` of
//! `MIN_VISE` and of VISE's latest release.

use std::mem::offset_of;

use super::{
    ABI_MAJOR, ERR_ABI_MISMATCH, ERR_INTERNAL, ERR_INVALID_ARG, Handle, HostApiV1, LogLevel, OK,
    PluginInfoV1, Status, StrView, TargetImageInfoV1,
};

/// What CI compiles against VISE's header.
const PROBE: &str = include_str!("../abi/vise_abi.c");

/// Offsets as the C compiler lays out `vise.h` on x64 (8-byte pointers), each also asserted in
/// [`PROBE`].
#[test]
fn layout_matches_the_header() {
    macro_rules! layout {
        ($check:ident, $ty:ty, $c:ident, $op:literal, $size:literal $(, $field:ident: $offset:literal)* $(,)?) => {{
            assert_eq!(size_of::<$ty>(), $size, stringify!($ty));
            $check(concat!("sizeof(", stringify!($c), ")"), $op, $size);
            $(
                assert_eq!(offset_of!($ty, $field), $offset, stringify!($ty.$field));
                $check(concat!("offsetof(", stringify!($c), ", ", stringify!($field), ")"), "==", $offset);
            )*
        }};
    }
    let mut missing = Vec::new();
    let mut check = |expr: &str, op: &str, value: usize| {
        let line = format!("_Static_assert({expr} {op} {value}, \"{expr}\");");
        if !PROBE.lines().any(|l| l.trim_end() == line) {
            missing.push(line);
        }
    };
    layout!(check, StrView, vise_str_view_t, "==", 16, data: 0, len: 8);
    layout!(check, Handle, vise_handle_t, "==", 8, id: 0, generation: 4);
    // a newer host's table is longer: only this prefix is read
    layout!(check, HostApiV1, vise_host_api_v1, ">=", 64,
        size: 0, abi_major: 4, abi_minor: 6, ctx: 8, log: 16, register_tick: 24, unregister_tick: 32,
        query_capability: 40, register_ui: 48, unregister_ui: 56,
    );
    layout!(check, PluginInfoV1, vise_plugin_info_v1, "==", 56,
        size: 0, abi_major: 4, abi_minor: 6, name: 8, version: 24, author: 40,
    );
    layout!(check, TargetImageInfoV1, vise_target_image_info_v1, "==", 40,
        size: 0, coff_timestamp: 4, base_address: 8, image_size: 16, build: 24,
    );
    check("sizeof(vise_status_t)", "==", size_of::<Status>());
    check("sizeof(vise_log_level_t)", "==", size_of::<LogLevel>());
    for (name, value) in [
        ("VISE_OK", OK),
        ("VISE_ERR_INVALID_ARG", ERR_INVALID_ARG),
        ("VISE_ERR_ABI_MISMATCH", ERR_ABI_MISMATCH),
        ("VISE_ERR_INTERNAL", ERR_INTERNAL),
        ("VISE_ABI_MAJOR", ABI_MAJOR.into()),
        ("VISE_LOG_TRACE", LogLevel::Trace as Status),
        ("VISE_LOG_DEBUG", LogLevel::Debug as Status),
        ("VISE_LOG_INFO", LogLevel::Info as Status),
        ("VISE_LOG_WARN", LogLevel::Warn as Status),
        ("VISE_LOG_ERROR", LogLevel::Error as Status),
    ] {
        check(name, "==", usize::try_from(value).unwrap());
    }
    assert!(
        missing.is_empty(),
        "abi/vise_abi.c lacks:\n{}",
        missing.join("\n")
    );
}
