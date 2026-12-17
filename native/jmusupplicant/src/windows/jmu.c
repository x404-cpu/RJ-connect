#include "auth.h"

ULONGLONG session_time(void)
{
    return GetTickCount64();
}

/* Match the Windows console client's strict CP936 encoding. A best-fit
   substitution would silently change the password supplied to the server. */
static unsigned int encode(const uint8_t *src, size_t len, uint8_t *out)
{
    if (!src || !len || len > MAX_USERNAME * 4 || memchr(src, 0, len))
        return 0;
    WCHAR wide[MAX_USERNAME] = {0};
    BOOL substituted = FALSE;
    int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, (const char *)src,
                                (int)len, wide, MAX_USERNAME);
    int size = n ? WideCharToMultiByte(936, WC_NO_BEST_FIT_CHARS, wide, n,
                                        (char *)out, MAX_USERNAME, NULL, &substituted) : 0;
    SecureZeroMemory(wide, sizeof(wide));
    return substituted ? 0 : (unsigned int)size;
}

static int open_adapter(const char *guid, NIC_STRUCT *nic, Capture **pcap)
{
    if (!guid || win_select_adapter(guid, nic) != 0)
        return JMU_ADAPTER;
    *pcap = capture_open(nic);
    return *pcap ? JMU_STOPPED : JMU_DRIVER;
}

int jmu_check(const char *guid)
{
    NIC_STRUCT nic;
    Capture *pcap = NULL;
    WSADATA winsock;
    if (WSAStartup(MAKEWORD(2, 2), &winsock))
        return JMU_OTHER;
    int result = open_adapter(guid, &nic, &pcap);
    capture_close(pcap);
    WSACleanup();
    return result;
}

int jmu_authenticate(const char *guid,
                     const uint8_t *account, size_t account_len,
                     const uint8_t *password, size_t password_len,
                     uint8_t service, jmu_callback callback, void *context)
{
    if (!guid || !callback || service > 3)
        return JMU_INVALID_INPUT;
    if (callback(context, JMU_POLL))
        return JMU_STOPPED;

    Session session = {0};
    int result = JMU_INVALID_INPUT;
    Credentials *c = &session.credentials;
    c->username_length = encode(account, account_len, c->username);
    c->password_length = encode(password, password_len, c->password);
    if (!c->username_length || !c->password_length)
        goto finish;
    switch (service) {
    case 0: memcpy(c->service_name, SERVICE_EDUCATION, sizeof(SERVICE_EDUCATION)); break;
    case 1: memcpy(c->service_name, SERVICE_CHINA_UNICOM, sizeof(SERVICE_CHINA_UNICOM)); break;
    case 2: memcpy(c->service_name, SERVICE_CHINA_MOBILE, sizeof(SERVICE_CHINA_MOBILE)); break;
    case 3: memcpy(c->service_name, SERVICE_CHINA_TELECOM, sizeof(SERVICE_CHINA_TELECOM)); break;
    }

    WSADATA winsock;
    if (WSAStartup(MAKEWORD(2, 2), &winsock)) {
        result = JMU_OTHER;
        goto finish;
    }
    Capture *pcap = NULL;
    result = open_adapter(guid, &session.nic, &pcap);
    if (pcap)
        result = run_session(&session, pcap, callback, context);
    capture_close(pcap);
    WSACleanup();
finish:
    SecureZeroMemory(&session, sizeof(session));
    return result;
}
