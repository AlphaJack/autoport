/* What Autoport's plugin reads of VISE's native plugin ABI (sdk/include/vise.h), on x64.
 *
 * CI's `vise-abi` job compiles this against vise.h of MIN_VISE
 * (crates/autoport-write/src/write/package.rs) and of VISE's latest release: a release that moves or
 * changes one of these fails there. The numbers are the Rust declarations' (crates/vise-plugin);
 * its test `layout_matches_the_header` fails when one of them is missing here.
 */
#include <stddef.h>
#include "vise.h"

/* Constants. */
_Static_assert(VISE_ABI_MAJOR == 1, "VISE_ABI_MAJOR");
_Static_assert(VISE_ABI_MINOR >= 11, "VISE_ABI_MINOR");
_Static_assert(sizeof(vise_status_t) == 4, "sizeof(vise_status_t)");
_Static_assert(VISE_OK == 0, "VISE_OK");
_Static_assert(VISE_ERR_INVALID_ARG == 1, "VISE_ERR_INVALID_ARG");
_Static_assert(VISE_ERR_ABI_MISMATCH == 2, "VISE_ERR_ABI_MISMATCH");
_Static_assert(VISE_ERR_NOT_SUPPORTED == 3, "VISE_ERR_NOT_SUPPORTED");
_Static_assert(VISE_ERR_ALREADY_REGISTERED == 4, "VISE_ERR_ALREADY_REGISTERED");
_Static_assert(VISE_ERR_OUT_OF_MEMORY == 5, "VISE_ERR_OUT_OF_MEMORY");
_Static_assert(VISE_ERR_NOT_FOUND == 6, "VISE_ERR_NOT_FOUND");
_Static_assert(VISE_ERR_UNAVAILABLE == 7, "VISE_ERR_UNAVAILABLE");
_Static_assert(VISE_ERR_INTERNAL == 8, "VISE_ERR_INTERNAL");
_Static_assert(VISE_HOOK_MAX_EXPECTED_BYTES == 32, "VISE_HOOK_MAX_EXPECTED_BYTES");
_Static_assert(sizeof(vise_log_level_t) == 4, "sizeof(vise_log_level_t)");
_Static_assert(VISE_LOG_TRACE == 0, "VISE_LOG_TRACE");
_Static_assert(VISE_LOG_DEBUG == 1, "VISE_LOG_DEBUG");
_Static_assert(VISE_LOG_INFO == 2, "VISE_LOG_INFO");
_Static_assert(VISE_LOG_WARN == 3, "VISE_LOG_WARN");
_Static_assert(VISE_LOG_ERROR == 4, "VISE_LOG_ERROR");

/* Structs. The host table only grows: Autoport requires ABI 1.11 and a table at least as long as
 * its own declaration. */
_Static_assert(sizeof(vise_str_view_t) == 16, "sizeof(vise_str_view_t)");
_Static_assert(offsetof(vise_str_view_t, data) == 0, "offsetof(vise_str_view_t, data)");
_Static_assert(offsetof(vise_str_view_t, len) == 8, "offsetof(vise_str_view_t, len)");
_Static_assert(sizeof(vise_handle_t) == 8, "sizeof(vise_handle_t)");
_Static_assert(offsetof(vise_handle_t, id) == 0, "offsetof(vise_handle_t, id)");
_Static_assert(offsetof(vise_handle_t, generation) == 4, "offsetof(vise_handle_t, generation)");
_Static_assert(sizeof(vise_host_api_v1) >= 240, "sizeof(vise_host_api_v1)");
_Static_assert(offsetof(vise_host_api_v1, size) == 0, "offsetof(vise_host_api_v1, size)");
_Static_assert(offsetof(vise_host_api_v1, abi_major) == 4, "offsetof(vise_host_api_v1, abi_major)");
_Static_assert(offsetof(vise_host_api_v1, abi_minor) == 6, "offsetof(vise_host_api_v1, abi_minor)");
_Static_assert(offsetof(vise_host_api_v1, ctx) == 8, "offsetof(vise_host_api_v1, ctx)");
_Static_assert(offsetof(vise_host_api_v1, log) == 16, "offsetof(vise_host_api_v1, log)");
_Static_assert(offsetof(vise_host_api_v1, register_tick) == 24, "offsetof(vise_host_api_v1, register_tick)");
_Static_assert(offsetof(vise_host_api_v1, unregister_tick) == 32, "offsetof(vise_host_api_v1, unregister_tick)");
_Static_assert(offsetof(vise_host_api_v1, query_capability) == 40, "offsetof(vise_host_api_v1, query_capability)");
_Static_assert(offsetof(vise_host_api_v1, register_ui) == 48, "offsetof(vise_host_api_v1, register_ui)");
_Static_assert(offsetof(vise_host_api_v1, unregister_ui) == 56, "offsetof(vise_host_api_v1, unregister_ui)");
_Static_assert(offsetof(vise_host_api_v1, target_image) == 96, "offsetof(vise_host_api_v1, target_image)");
_Static_assert(offsetof(vise_host_api_v1, register_hook) == 216, "offsetof(vise_host_api_v1, register_hook)");
_Static_assert(offsetof(vise_host_api_v1, unregister_hook) == 224, "offsetof(vise_host_api_v1, unregister_hook)");
_Static_assert(offsetof(vise_host_api_v1, read_log) == 232, "offsetof(vise_host_api_v1, read_log)");
_Static_assert(sizeof(vise_hook_desc_v1) == 48, "sizeof(vise_hook_desc_v1)");
_Static_assert(offsetof(vise_hook_desc_v1, size) == 0, "offsetof(vise_hook_desc_v1, size)");
_Static_assert(offsetof(vise_hook_desc_v1, flags) == 4, "offsetof(vise_hook_desc_v1, flags)");
_Static_assert(offsetof(vise_hook_desc_v1, target_rva) == 8, "offsetof(vise_hook_desc_v1, target_rva)");
_Static_assert(offsetof(vise_hook_desc_v1, detour) == 16, "offsetof(vise_hook_desc_v1, detour)");
_Static_assert(offsetof(vise_hook_desc_v1, original) == 24, "offsetof(vise_hook_desc_v1, original)");
_Static_assert(offsetof(vise_hook_desc_v1, expected) == 32, "offsetof(vise_hook_desc_v1, expected)");
_Static_assert(offsetof(vise_hook_desc_v1, expected_len) == 40, "offsetof(vise_hook_desc_v1, expected_len)");
_Static_assert(offsetof(vise_hook_desc_v1, reserved) == 44, "offsetof(vise_hook_desc_v1, reserved)");
_Static_assert(sizeof(vise_plugin_info_v1) == 56, "sizeof(vise_plugin_info_v1)");
_Static_assert(offsetof(vise_plugin_info_v1, size) == 0, "offsetof(vise_plugin_info_v1, size)");
_Static_assert(offsetof(vise_plugin_info_v1, abi_major) == 4, "offsetof(vise_plugin_info_v1, abi_major)");
_Static_assert(offsetof(vise_plugin_info_v1, abi_minor) == 6, "offsetof(vise_plugin_info_v1, abi_minor)");
_Static_assert(offsetof(vise_plugin_info_v1, name) == 8, "offsetof(vise_plugin_info_v1, name)");
_Static_assert(offsetof(vise_plugin_info_v1, version) == 24, "offsetof(vise_plugin_info_v1, version)");
_Static_assert(offsetof(vise_plugin_info_v1, author) == 40, "offsetof(vise_plugin_info_v1, author)");
_Static_assert(sizeof(vise_target_image_info_v1) == 40, "sizeof(vise_target_image_info_v1)");
_Static_assert(offsetof(vise_target_image_info_v1, size) == 0, "offsetof(vise_target_image_info_v1, size)");
_Static_assert(offsetof(vise_target_image_info_v1, coff_timestamp) == 4, "offsetof(vise_target_image_info_v1, coff_timestamp)");
_Static_assert(offsetof(vise_target_image_info_v1, base_address) == 8, "offsetof(vise_target_image_info_v1, base_address)");
_Static_assert(offsetof(vise_target_image_info_v1, image_size) == 16, "offsetof(vise_target_image_info_v1, image_size)");
_Static_assert(offsetof(vise_target_image_info_v1, build) == 24, "offsetof(vise_target_image_info_v1, build)");

/* Signatures: the two exports VISE looks up in autoport.asi by name, and the host calls Autoport
 * makes (crates/autoport-vise/src/entry/windows.rs, crates/vise-plugin/src/lib.rs). The hook's
 * detour and original are `void *`: their signature is the game function's. */
#define SAME(a, b) _Static_assert(__builtin_types_compatible_p(a, b), #a)
#define HOST(field) __typeof__(((vise_host_api_v1 *)0)->field)
SAME(vise_plugin_entry_fn, vise_status_t (*)(const vise_host_api_v1 *, vise_plugin_info_v1 *));
SAME(vise_plugin_start_early_fn, void (*)(const vise_target_image_info_v1 *));
SAME(vise_tick_fn, void (*)(void *, double));
SAME(vise_ui_fn, void (*)(void *));
SAME(HOST(log), void (*)(void *, vise_log_level_t, vise_str_view_t));
SAME(HOST(register_tick), vise_status_t (*)(void *, vise_tick_fn, void *, vise_handle_t *));
SAME(HOST(unregister_tick), vise_status_t (*)(void *, vise_handle_t));
SAME(HOST(query_capability), vise_status_t (*)(void *, vise_str_view_t, int32_t *));
SAME(HOST(register_ui), vise_status_t (*)(void *, vise_str_view_t, vise_ui_fn, void *, vise_handle_t *));
SAME(HOST(unregister_ui), vise_status_t (*)(void *, vise_handle_t));
SAME(HOST(target_image), vise_status_t (*)(void *, vise_target_image_info_v1 *));
SAME(HOST(register_hook), vise_status_t (*)(void *, const vise_hook_desc_v1 *, vise_handle_t *));
SAME(HOST(unregister_hook), vise_status_t (*)(void *, vise_handle_t));
