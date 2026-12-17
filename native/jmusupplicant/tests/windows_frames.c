#include "construct_eap_frames.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static Session session = {
    .nic = {.nic_MAC = {0x02, 0x11, 0x22, 0x33, 0x44, 0x55}},
    .credentials = {.password = "sample", .password_length = 6}
};
#define CHECK(expr) do { \
    if (!(expr)) { \
        fprintf(stderr, "%s:%d (username length %u): %s\n", \
                __FILE__, __LINE__, session.credentials.username_length, #expr); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

static const uint8_t server[] = {0x02, 0x66, 0x77, 0x88, 0x99, 0xaa};

static void check_header(const uint8_t *frame, const uint8_t *dst, uint8_t type)
{
    CHECK(memcmp(frame, dst, 6) == 0);
    CHECK(memcmp(frame + 6, session.nic.nic_MAC, 6) == 0);
    CHECK(frame[12] == 0x88 && frame[13] == 0x8e);
    CHECK(frame[14] == 1 && frame[15] == type);
}

static void check_vendor_data(const uint8_t *data, size_t service_offset)
{
    CHECK(memcmp(data + 90, session.nic.nic_MAC, 6) == 0);
    CHECK(data[service_offset - 2] == 0x39 && data[service_offset - 1] == 0x22);
    CHECK(memcmp(data + service_offset, session.credentials.service_name, sizeof(session.credentials.service_name)) == 0);
}

static void check_response(const uint8_t *frame, uint8_t method, size_t name_offset)
{
    const size_t length = name_offset + session.credentials.username_length - 18;
    check_header(frame, server, 0);
    CHECK(frame[16] == 0 && frame[17] == length);
    CHECK(frame[18] == 2 && frame[19] == 0x42);
    CHECK(frame[20] == 0 && frame[21] == length && frame[22] == method);
    CHECK(memcmp(frame + name_offset, session.credentials.username, session.credentials.username_length) == 0);
    check_vendor_data(frame + 18 + length, method == 1 ? 337 : 353);
}

static void test_responses(unsigned int n)
{
    /* MD5 of identifier 0x42, ASCII "sample" and the 16 bytes 00..0f. */
    static const uint8_t digest[] = {
        0xa9, 0x49, 0x83, 0xd6, 0x75, 0x66, 0xe9, 0xd0,
        0x02, 0x54, 0xab, 0xee, 0x01, 0x3d, 0x30, 0x5f
    };
    uint8_t request[40] = { [12] = 0x88, 0x8e, 1, 0, 0, 5, 1, 0x42, 0, 5, 1 };
    memcpy(request + 6, server, 6);
    memset(session.credentials.username, '7', n);
    session.credentials.username[n] = '\0';
    session.credentials.username_length = n;
    CHECK(construct_eap_response_identity_frame(&session, request) == 529 + n);
    check_response(session.identity, 1, 23);

    request[17] = request[21] = 22;
    request[22] = 4;
    request[23] = 16;
    for (int i = 0; i < 16; ++i)
        request[24 + i] = (uint8_t)i;
    CHECK(construct_eap_response_md5_challenge_frame(&session, request) == 562 + n);
    check_response(session.challenge, 4, 40);
    CHECK(session.challenge[23] == 16);
    CHECK(memcmp(session.challenge + 24, digest, sizeof(digest)) == 0);
}

int main(void)
{
    /* The network settings and expected CRC bytes in the original Identity. */
    static const uint8_t prefix[] = {
        0xff, 0xff, 0x37, 0x77, 0xff, 0xaf, 0xf7, 0xff, 0xe5, 0x00, 0x00, 0x00,
        0xff, 0xaf, 0xf7, 0xff, 0x80, 0x43, 0x26, 0xb7, 0x87, 0xca, 0x9e
    };
    session.nic.ipaddr.s_addr = htonl(0x0a100058);
    session.nic.netmask.s_addr = htonl(0xffffff00);
    session.nic.gateway.s_addr = htonl(0x0a1000fe);
    session.nic.dns.s_addr = htonl(0x3d9b121e);
    static const uint8_t multicast[] = {1, 0xd0, 0xf8, 0, 0, 3};
    /* Two message bytes followed by the vendor extension with encoded key 1. */
    uint8_t success[163] = {
        [12] = 0x88, 0x8e, 1, 0, 0, 4, 3, 0x42, 0, 4,
        [27] = 2, 'O', 'K', [159] = 0xff, 0xff, 0xff, 0x7f
    };
    memcpy(success + 6, server, 6);
    memcpy(session.credentials.service_name, SERVICE_EDUCATION, sizeof(SERVICE_EDUCATION));
    CHECK(construct_eapol_start_frame(&session) == 524);
    check_header(session.start, multicast, 1);
    CHECK(session.start[16] == 0 && session.start[17] == 0);
    check_vendor_data(session.start + 18, 337);
    CHECK(memcmp(session.start + 18, prefix, sizeof(prefix)) == 0);

    test_responses(1);
    test_responses(9);
    test_responses(64);

    CHECK(construct_eapol_heartbeat_frame(&session, success) == 45);
    check_header(session.heartbeat, server, 0xbf);
    CHECK(memcmp(session.heartbeat + 24, "\xff\xff\xf7\xcb", 4) == 0);
    CHECK(memcmp(session.heartbeat + 34, "\xff\xff\xf7\x2b", 4) == 0);
    return EXIT_SUCCESS;
}
