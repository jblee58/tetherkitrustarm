#include "tether_core.h"

#include <dispatch/dispatch.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <xpc/xpc.h>

typedef struct {
    atomic_int refcount;
    atomic_flag completed;
    void *context;
    tether_xpc_callback_t callback;
    xpc_connection_t connection;
    dispatch_source_t timer;
} tether_xpc_state_t;

static tether_xpc_state_t *state_retain(tether_xpc_state_t *state) {
    atomic_fetch_add_explicit(&state->refcount, 1, memory_order_relaxed);
    return state;
}

static void state_release(void *ptr) {
    tether_xpc_state_t *state = (tether_xpc_state_t *)ptr;
    if (!state) {
        return;
    }
    if (atomic_fetch_sub_explicit(&state->refcount, 1, memory_order_acq_rel) == 1) {
        free(state);
    }
}

static void finish_xpc_call(tether_xpc_state_t *state,
                            const char *reply_json,
                            const char *error_msg) {
    if (atomic_flag_test_and_set_explicit(&state->completed, memory_order_acq_rel)) {
        return;
    }

    // Copy strings before cancelling/releasing connection or timer, since XPC
    // objects own the backing pointers of reply_json / error_msg.
    char *reply_copy = reply_json ? strdup(reply_json) : NULL;
    char *err_copy = error_msg ? strdup(error_msg) : NULL;

    dispatch_source_t timer = state->timer;
    state->timer = NULL;
    if (timer) {
        dispatch_source_cancel(timer);
        dispatch_release(timer);
    }

    xpc_connection_t conn = state->connection;
    state->connection = NULL;
    if (conn) {
        xpc_connection_cancel(conn);
        xpc_release(conn);
    }

    state->callback(state->context, reply_copy, err_copy);

    free(reply_copy);
    free(err_copy);
}

void tether_xpc_call_async(const char *service_name,
                           const char *payload_json,
                           uint32_t timeout_ms,
                           void *context,
                           tether_xpc_callback_t callback) {
    if (!service_name || !payload_json || !callback) {
        if (callback) {
            callback(context, NULL, "invalid XPC arguments");
        }
        return;
    }

    tether_xpc_state_t *state = calloc(1, sizeof(tether_xpc_state_t));
    if (!state) {
        callback(context, NULL, "out of memory");
        return;
    }
    // 1 initial ref for this function scope; extra refs are retained for
    // connection finalizer, timer finalizer, and the reply block.
    atomic_init(&state->refcount, 1);
    atomic_flag_clear(&state->completed);
    state->context = context;
    state->callback = callback;

    dispatch_queue_t queue = dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0);
    xpc_connection_t conn = xpc_connection_create_mach_service(
        service_name, queue, XPC_CONNECTION_MACH_SERVICE_PRIVILEGED);

    if (!conn) {
        state_release(state);
        callback(context, NULL, "xpc_connection_create_mach_service failed");
        return;
    }

    state->connection = conn;

    // Connection finalizer releases `state` ONLY after all connection blocks
    // (event handler + pending reply handlers) have completed and torn down.
    xpc_connection_set_context(conn, state_retain(state));
    xpc_connection_set_finalizer_f(conn, state_release);

    xpc_connection_set_event_handler(conn, ^(xpc_object_t event) {
        if (xpc_get_type(event) == XPC_TYPE_ERROR) {
            const char *desc = xpc_dictionary_get_string(event, XPC_ERROR_KEY_DESCRIPTION);
            finish_xpc_call(state, NULL, desc ? desc : "XPC connection error");
        }
    });

    dispatch_source_t timer = dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER, 0, 0, queue);
    state->timer = timer;
    dispatch_set_context(timer, state_retain(state));
    dispatch_set_finalizer_f(timer, state_release);

    uint64_t ns = (uint64_t)timeout_ms * NSEC_PER_MSEC;
    dispatch_source_set_timer(
        timer,
        dispatch_time(DISPATCH_TIME_NOW, (int64_t)ns),
        DISPATCH_TIME_FOREVER,
        50 * NSEC_PER_MSEC
    );
    dispatch_source_set_event_handler(timer, ^{
        finish_xpc_call(state, NULL, "Délai d'attente dépassé (timeout IPC 3s) : l'assistant privilégié ne répond pas.");
    });
    dispatch_resume(timer);

    xpc_connection_resume(conn);

    xpc_object_t msg = xpc_dictionary_create(NULL, NULL, 0);
    xpc_dictionary_set_string(msg, "payload", payload_json);

    state_retain(state);
    xpc_connection_send_message_with_reply(conn, msg, queue, ^(xpc_object_t reply) {
        if (xpc_get_type(reply) == XPC_TYPE_ERROR) {
            const char *desc = xpc_dictionary_get_string(reply, XPC_ERROR_KEY_DESCRIPTION);
            finish_xpc_call(state, NULL, desc ? desc : "XPC reply error");
        } else if (xpc_get_type(reply) != XPC_TYPE_DICTIONARY) {
            finish_xpc_call(state, NULL, "Unexpected XPC reply type");
        } else {
            const char *json = xpc_dictionary_get_string(reply, "payload");
            if (!json) {
                finish_xpc_call(state, NULL, "Missing payload in XPC reply");
            } else {
                finish_xpc_call(state, json, NULL);
            }
        }
        state_release(state);
    });
    xpc_release(msg);

    // Release initial scope ref; `state` stays alive until conn, timer, and
    // reply block have all finished.
    state_release(state);
}
