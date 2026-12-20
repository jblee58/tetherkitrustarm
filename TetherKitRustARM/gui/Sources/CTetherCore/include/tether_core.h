#pragma once

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

const char *tether_core_version(void);
char *tether_core_check_environment_json(void);
char *tether_core_discover_devices_json(void);
char *tether_core_snapshot_json(void);
char *tether_core_enable_adb_tethering_json(const char *serial);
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
