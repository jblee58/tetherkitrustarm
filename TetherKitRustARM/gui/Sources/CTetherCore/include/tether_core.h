#pragma once

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

const char *tether_core_version(void);
const char *tether_core_semver(void);
char *tether_core_embedded_changelog(void);
char *tether_core_check_environment_json(void);
char *tether_core_discover_devices_json(void);
char *tether_core_snapshot_json(void);
char *tether_core_enable_adb_tethering_json(const char *serial);

// Isolated, lazily-initialized Plexo module (never initializes on app boot)
char *tether_plexo_status_json(void);
char *tether_plexo_init_and_scan_json(void);
char *tether_plexo_probe_url_json(const char *url);
char *tether_plexo_start_download_json(const char *req_json);
char *tether_plexo_cancel_json(void);
char *tether_plexo_set_policy_json(const char *policy_json);
char *tether_plexo_reset_usage_json(void);

void tether_core_free_string(char *ptr);

typedef void (*tether_xpc_callback_t)(void *context, const char *reply_json, const char *error_msg);

/// Sends a single JSON payload over Mach XPC to `service_name` with a strict
/// libdispatch timer timeout (`timeout_ms`). Guaranteed to invoke `callback`
/// exactly once even if launchd / SMAppService stalls.
void tether_xpc_call_async(const char *service_name,
                           const char *payload_json,
                           uint32_t timeout_ms,
                           void *context,
                           tether_xpc_callback_t callback);

#ifdef __cplusplus
}
#endif
