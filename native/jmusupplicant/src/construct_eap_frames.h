#ifndef CONSTRUCT_FRAMES_
#define CONSTRUCT_FRAMES_

#include <stddef.h>
#include "init.h"
#include "mentohust_encryption/mento_myfun.h"

enum {
    MAX_USERNAME = ACCOUNT_SIZE - 1,
    VENDOR_LENGTH = 506,
    CHALLENGE_LENGTH = 16
};

typedef struct {
    NIC_STRUCT nic;
    Credentials credentials;
    EchoState echo;
    uint8_t start[18 + VENDOR_LENGTH];
    uint8_t identity[23 + MAX_USERNAME + VENDOR_LENGTH];
    uint8_t challenge[40 + MAX_USERNAME + VENDOR_LENGTH + CHALLENGE_LENGTH];
    uint8_t heartbeat[45];
} Session;

/* Callers validate the received frame first. Return the actual wire length. */
size_t construct_eapol_start_frame(Session *session);
size_t construct_eap_response_identity_frame(Session *session, const uint8_t *frame);
size_t construct_eap_response_md5_challenge_frame(Session *session, const uint8_t *frame);
size_t construct_eapol_heartbeat_frame(Session *session, const uint8_t *frame);

#endif
