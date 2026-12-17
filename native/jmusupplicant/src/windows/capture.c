#include "capture.h"

#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>

/* Npcap's Windows C ABI. Only the runtime DLLs are needed on this machine. */
typedef struct pcap pcap_t;
struct pcap_pkthdr {
    struct timeval ts;
    uint32_t caplen, len;
};
struct bpf_program {
    unsigned int bf_len;
    struct bpf_insn *bf_insns;
};

struct Capture {
    HMODULE dll;
    pcap_t *handle;
    pcap_t *(__cdecl *open_live)(const char *, int, int, int, char *);
    int (__cdecl *compile)(pcap_t *, struct bpf_program *, const char *, int, uint32_t);
    int (__cdecl *setfilter)(pcap_t *, struct bpf_program *);
    void (__cdecl *freecode)(struct bpf_program *);
    int (__cdecl *next_ex)(pcap_t *, struct pcap_pkthdr **, const uint8_t **);
    int (__cdecl *sendpacket)(pcap_t *, const uint8_t *, int);
    void (__cdecl *close)(pcap_t *);
};

void capture_close(Capture *pcap)
{
    if (!pcap)
        return;
    if (pcap->handle)
        pcap->close(pcap->handle);
    if (pcap->dll)
        FreeLibrary(pcap->dll);
    free(pcap);
}

static int load_npcap(Capture *pcap)
{
    static const WCHAR suffix[] = L"\\Npcap\\wpcap.dll";
    WCHAR path[MAX_PATH];
    UINT length = GetSystemDirectoryW(path, MAX_PATH);
    if (!length || length > MAX_PATH - sizeof(suffix) / sizeof(WCHAR))
        return -1;
    memcpy(path + length, suffix, sizeof(suffix));
    /* Resolve Packet.dll beside wpcap.dll, never in the working directory. */
    pcap->dll = LoadLibraryExW(path, NULL, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR |
                                          LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!pcap->dll)
        return -1;

#define LOAD(fn) do {                                                         \
        FARPROC symbol = GetProcAddress(pcap->dll, "pcap_" #fn);              \
        if (!symbol)                                                          \
            return -1;                                                        \
        memcpy(&pcap->fn, &symbol, sizeof(pcap->fn));                         \
    } while (0)
    LOAD(open_live);
    LOAD(compile);
    LOAD(setfilter);
    LOAD(freecode);
    LOAD(next_ex);
    LOAD(sendpacket);
    LOAD(close);
#undef LOAD
    return 0;
}

Capture *capture_open(const NIC_STRUCT *nic)
{
    Capture *pcap = calloc(1, sizeof(*pcap));
    if (!pcap || load_npcap(pcap) != 0)
        goto fail;

    char err[256] = {0}, mac[18], filter[160];
    struct bpf_program program = {0};
    /* Npcap's finite read timeout drives cancellation and heartbeat checks. */
    pcap->handle = pcap->open_live(nic->nic_name, 4096, 0, 150, err);
    if (!pcap->handle)
        goto fail;

    const uint8_t *m = nic->nic_MAC;
    snprintf(mac, sizeof(mac), "%02x:%02x:%02x:%02x:%02x:%02x",
             m[0], m[1], m[2], m[3], m[4], m[5]);
    snprintf(filter, sizeof(filter),
             "ether proto 0x888e and not ether src %s and "
             "(ether dst %s or ether dst 01:80:c2:00:00:03)", mac, mac);
    if (pcap->compile(pcap->handle, &program, filter, 1, nic->netmask.s_addr) < 0)
        goto fail;
    int result = pcap->setfilter(pcap->handle, &program);
    pcap->freecode(&program);
    if (result < 0)
        goto fail;
    return pcap;

fail:
    capture_close(pcap);
    return NULL;
}

int capture_next(Capture *pcap, const uint8_t **frame, size_t *length)
{
    struct pcap_pkthdr *header = NULL;
    int result = pcap->next_ex(pcap->handle, &header, frame);
    *length = result == 1 ? header->caplen : 0;
    return result;
}

int capture_send(Capture *pcap, const uint8_t *frame, size_t length)
{
    if (!frame || length < 14 || length > INT_MAX)
        return -1;
    return pcap->sendpacket(pcap->handle, frame, (int)length);
}
