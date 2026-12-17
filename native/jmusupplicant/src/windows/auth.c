/* Ruijie Connect port of jmuSupplicant's Windows EAPOL state machine. */
#include "auth.h"

static unsigned int read16(const uint8_t *p)
{
    return ((unsigned int)p[0] << 8) | p[1];
}

static int valid_packet(const Session *s, const uint8_t *p, size_t n)
{
    static const uint8_t group[] = {1, 0x80, 0xc2, 0, 0, 3};
    if (!p || n < 22 || read16(p + 12) != 0x888e || p[15] != 0 ||
        (memcmp(p, s->nic.nic_MAC, 6) && memcmp(p, group, 6)) ||
        !memcmp(p + 6, s->nic.nic_MAC, 6) || (p[6] & 1))
        return 0;
    const unsigned int body = read16(p + 16), eap = read16(p + 20);
    return eap >= 4 && body >= eap && body <= n - 18;
}

static int io_error(const Session *s, int online)
{
    return online || !win_connected(&s->nic) ? JMU_DISCONNECTED : JMU_DRIVER;
}

int run_session(Session *s, Capture *pcap, jmu_callback callback, void *context)
{
    enum jmu_event state = JMU_STARTED;
    uint8_t peer[6] = {0};
    enum { WAIT_MS = 12000, HEARTBEAT_MS = 20000 };
    const size_t start_size = construct_eapol_start_frame(s);
    if (callback(context, JMU_POLL))
        goto cancelled;
    if (capture_send(pcap, s->start, start_size) != 0)
        return io_error(s, 0);
    if (callback(context, JMU_STARTED))
        goto cancelled;



    ULONGLONG deadline = session_time() + WAIT_MS;
    ULONGLONG link_check = session_time() + 1000;
    unsigned int retries = 0;
    int has_echo = 0;

    while (!callback(context, JMU_POLL)) {
        ULONGLONG now = session_time();
        if (now >= link_check) {
            if (!win_connected(&s->nic))
                return JMU_DISCONNECTED;
            link_check = now + 1000;
        }
        if (state == JMU_ONLINE) {
            if (has_echo && now >= deadline) {
                fillEchoPacket(&s->echo, s->heartbeat);
                if (capture_send(pcap, s->heartbeat, sizeof(s->heartbeat)) != 0)
                    return JMU_DISCONNECTED;
                if (callback(context, JMU_HEARTBEAT))
                    goto cancelled;
                deadline = now + HEARTBEAT_MS;
            }
        } else if (now >= deadline) {
            return JMU_TIMEOUT;
        } else if (state == JMU_STARTED && retries < 2 &&
                   now >= deadline - (2 - retries) * 4000) {
            /* Retry Start only. Never resubmit a rejected login. */
            if (capture_send(pcap, s->start, start_size) != 0)
                return io_error(s, 0);
            ++retries;
        }

        size_t n;
        const uint8_t *p;
        int result = capture_next(pcap, &p, &n);
        if (callback(context, JMU_POLL))
            goto cancelled;
        if (result < 0)
            return io_error(s, state == JMU_ONLINE);
        if (!result || !valid_packet(s, p, n))
            continue;
        if (state != JMU_STARTED && memcmp(peer, p + 6, sizeof(peer)))
            continue;
        unsigned int eap_length = read16(p + 20);
        if (p[18] == 1 && eap_length >= 5 && p[22] == 1) {
            if (state == JMU_STARTED)
                memcpy(peer, p + 6, sizeof(peer));
            size_t size = construct_eap_response_identity_frame(s, p);
            if (!size || capture_send(pcap, s->identity, size) != 0)
                return io_error(s, state == JMU_ONLINE);
            if (state != JMU_IDENTITY)
                deadline = session_time() + WAIT_MS;
            state = JMU_IDENTITY;
        } else if (p[18] == 1 && eap_length >= 22 && p[22] == 4 &&
                   p[23] == CHALLENGE_LENGTH &&
                   (state == JMU_IDENTITY || state == JMU_CHALLENGE)) {
            size_t size = construct_eap_response_md5_challenge_frame(s, p);
            int sent = size ? capture_send(pcap, s->challenge, size) : -1;
            SecureZeroMemory(s->challenge, sizeof(s->challenge));
            if (sent != 0)
                return io_error(s, 0);
            if (state != JMU_CHALLENGE)
                deadline = session_time() + WAIT_MS;
            state = JMU_CHALLENGE;
        } else if (p[18] == 4 && state != JMU_STARTED) {
            return state == JMU_ONLINE ? JMU_DISCONNECTED : JMU_REJECTED;
        } else if (p[18] == 3 && state == JMU_CHALLENGE) {
            /* getEchoKey reads four bytes at 0x1c + notice size + 0x69 + 24. */
            has_echo = n >= 28 && p[26] == 0 && n >= 161u + p[27];
            if (has_echo) {
                size_t size = construct_eapol_heartbeat_frame(s, p);
                if (capture_send(pcap, s->heartbeat, size) != 0)
                    return JMU_DISCONNECTED;
                deadline = session_time() + HEARTBEAT_MS;
            }
            state = JMU_ONLINE;
        } else {
            continue;
        }
        if (callback(context, state))
            goto cancelled;
    }
cancelled:
    /* On intentional cancellation, release only our established session. */
    if (state == JMU_ONLINE && win_connected(&s->nic)) {
        uint8_t logoff[60] = {0};
        memcpy(logoff, peer, 6);
        memcpy(logoff + 6, s->nic.nic_MAC, 6);
        logoff[12] = 0x88;
        logoff[13] = 0x8e;
        logoff[14] = 1;
        logoff[15] = 2;
        capture_send(pcap, logoff, sizeof(logoff));
    }
    return JMU_STOPPED;
}
