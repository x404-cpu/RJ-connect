#include "windows/auth.h"
#include "windows/capture.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static Session session = {
    .nic = {.nic_MAC = {0x02, 0x11, 0x22, 0x33, 0x44, 0x55}},
    .credentials = {.username = "123456789", .username_length = 9,
                    .password = "sample", .password_length = 6}
};
enum scenario { SUCCESS, REJECT, DISCONNECT, UNPLUG, TIMEOUT, PLAIN, CANCEL };
static enum scenario scenario;
static ULONGLONG now;
static int sent, heartbeats;
static int state;
static const uint8_t server[] = {0x02, 0x66, 0x77, 0x88, 0x99, 0xaa};
enum step { SHORT_FRAME, WRONG_MAC, IDENTITY, BAD_SIZE, WRONG_PEER, CHALLENGE, RESULT, END };
static enum step next;

#define CHECK(expr) do { \
    if (!(expr)) { \
        fprintf(stderr, "%s:%d (scenario=%d next=%d sent=%d): %s\n", \
                __FILE__, __LINE__, (int)scenario, (int)next, sent, #expr); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

ULONGLONG session_time(void)
{
    return now;
}

int win_connected(const NIC_STRUCT *nic)
{
    CHECK(nic == &session.nic);
    return scenario != UNPLUG;
}

static int callback(void *context, int event)
{
    CHECK(context == &session);
    if (event == JMU_HEARTBEAT) {
        CHECK(state == JMU_ONLINE);
        return ++heartbeats == 2;
    }
    if (event != JMU_POLL)
        state = event;
    return (scenario == CANCEL && state == JMU_IDENTITY) ||
           (scenario == PLAIN && state == JMU_ONLINE && now >= 60000);
}

/* All I/O is scripted. Extra reads or replies to malformed frames fail the test. */
int capture_next(Capture *pcap, const uint8_t **frame, size_t *length)
{
    static uint8_t packet[163];
    CHECK(!pcap);
    if (scenario == TIMEOUT) {
        CHECK(sent <= 3 && state == JMU_STARTED && now < 12000);
        now += 4000;
        return 0;
    }
    if (next == END) {
        CHECK(state == JMU_ONLINE && now < 60000);
        if (scenario == DISCONNECT) {
            packet[18] = 4;
            *frame = packet;
            *length = 22;
            return 1;
        }
        now += 20000;
        return 0;
    }
    memset(packet, 0, sizeof(packet));
    memcpy(packet, session.nic.nic_MAC, 6);
    memcpy(packet + 6, server, 6);
    packet[12] = 0x88;
    packet[13] = 0x8e;
    packet[14] = 1;
    packet[18] = 1;
    packet[19] = 0x42;
    *frame = packet;
    *length = 60;
    if (next <= IDENTITY) {
        CHECK(sent == 1 && state == JMU_STARTED);
        packet[17] = packet[21] = 5;
        packet[22] = 1;
        if (next == SHORT_FRAME)
            *length = 14;
        if (next == WRONG_MAC)
            packet[5] ^= 1;
    } else if (next <= CHALLENGE) {
        CHECK(sent == 2 && state == JMU_IDENTITY);
        packet[17] = packet[21] = 22;
        packet[19] = 0x43;
        packet[22] = 4;
        packet[23] = next == BAD_SIZE ? 17 : 16;
        if (next == WRONG_PEER)
            packet[11] ^= 1;
        for (int i = 0; i < 16; ++i)
            packet[24 + i] = (uint8_t)i;
    } else {
        CHECK(sent == 3 && state == JMU_CHALLENGE);
        packet[17] = packet[21] = 4;
        packet[18] = scenario == REJECT ? 4 : 3;
        packet[19] = 0x43;
        packet[24] = 0x13;
        packet[25] = 0x11;
        packet[27] = 2;
        memcpy(packet + 28, scenario == REJECT ? "NO" : "OK", 2);
        if (scenario != REJECT && scenario != PLAIN) {
            memcpy(packet + 159, "\xff\xff\xff\x7f", 4);
            *length = sizeof(packet);
        }
    }
    ++next;
    return 1;
}

int capture_send(Capture *pcap, const uint8_t *frame, size_t length)
{
    CHECK(length >= 18 && memcmp(frame + 6, session.nic.nic_MAC, 6) == 0);
    CHECK(!pcap);
    if (scenario == TIMEOUT) {
        CHECK(next == SHORT_FRAME && length == 524 && frame[15] == 1);
        ++sent;
        return 0;
    }
    if (sent)
        CHECK(memcmp(frame, server, 6) == 0);
    if (frame[15] == 2) {
        CHECK((scenario == SUCCESS || scenario == PLAIN) && state == JMU_ONLINE);
        CHECK(length == 60 && !frame[16] && !frame[17]);
        ++sent;
        return 0;
    }
    switch (sent++) {
    case 0:
        CHECK(next == SHORT_FRAME && length == 524 && frame[15] == 1);
        break;
    case 1:
        CHECK(next == BAD_SIZE && length == 538);
        CHECK(frame[18] == 2 && frame[19] == 0x42 && frame[22] == 1);
        break;
    case 2:
        CHECK(next == RESULT && length == 571);
        CHECK(frame[18] == 2 && frame[19] == 0x43 && frame[22] == 4);
        break;
    case 3:
    case 4:
    case 5:
        CHECK(scenario != REJECT && next == END && length == 45 && frame[15] == 0xbf);
        break;
    default:
        CHECK(0);
    }
    return 0;
}

int main(void)
{
    memcpy(session.credentials.service_name, SERVICE_EDUCATION, sizeof(SERVICE_EDUCATION));
    const int results[] = {JMU_STOPPED, JMU_REJECTED, JMU_DISCONNECTED, JMU_DISCONNECTED,
                           JMU_TIMEOUT, JMU_STOPPED, JMU_STOPPED};
    const int sends[] = {7, 3, 4, 4, 3, 4, 2};
    for (scenario = SUCCESS; scenario <= CANCEL; ++scenario) {
        next = SHORT_FRAME;
        now = sent = state = heartbeats = 0;
        int result = run_session(&session, NULL, callback, &session);
        CHECK(result == results[scenario]);
        CHECK(sent == sends[scenario]);
        CHECK(heartbeats == (scenario == SUCCESS ? 2 : 0));
        for (size_t i = 0; i < sizeof(session.challenge); ++i)
            CHECK(!session.challenge[i]);
    }
    return EXIT_SUCCESS;
}

