#ifndef JMU_WINDOWS_API_H
#define JMU_WINDOWS_API_H

#include <stddef.h>
#include <stdint.h>

enum jmu_result {
    JMU_STOPPED = 0,
    JMU_REJECTED = 1,
    JMU_TIMEOUT = 2,
    JMU_DISCONNECTED = 3,
    JMU_ADAPTER = 4,
    JMU_DRIVER = 5,
    JMU_INVALID_INPUT = 6,
    JMU_OTHER = 7
};

enum jmu_event {
    JMU_POLL = 0,
    JMU_STARTED = 1,
    JMU_IDENTITY = 2,
    JMU_CHALLENGE = 3,
    JMU_ONLINE = 4,
    JMU_HEARTBEAT = 5
};

/* Called synchronously on the invoking thread. Return nonzero to stop. */
typedef int (*jmu_callback)(void *context, int event);

int jmu_check(const char *guid);

/* guid is a NUL-terminated adapter GUID. The UTF-8 credentials are borrowed
   for this call only. No input pointer or callback escapes this function. */
int jmu_authenticate(const char *guid,
                     const uint8_t *account, size_t account_len,
                     const uint8_t *password, size_t password_len,
                     uint8_t service, jmu_callback callback, void *context);

#endif
