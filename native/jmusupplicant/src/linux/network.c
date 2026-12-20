#include "../windows/capture.h"
#include <errno.h>
#include <ifaddrs.h>
#include <linux/if_packet.h>
#include <net/ethernet.h>
#include <net/if.h>
#include <net/if_arp.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

struct Capture {
    int fd;
    uint8_t frame[65536];
};

static void network_info(NIC_STRUCT *nic)
{
    char line[512], name[256];
    FILE *f = fopen("/proc/net/route", "r");
    if (f) {
        unsigned dest, gateway, flags;
        while (fgets(line, sizeof(line), f)) {
            if (sscanf(line, "%255s %x %x %x", name, &dest, &gateway, &flags) == 4 &&
                !strcmp(name, nic->nic_name) && !dest && (flags & 3) == 3) {
                nic->gateway.s_addr = gateway;
                break;
            }
        }
        fclose(f);
    }
    f = fopen("/etc/resolv.conf", "r");
    if (f) {
        while (fgets(line, sizeof(line), f))
            if (sscanf(line, " nameserver %255s", name) == 1 &&
                inet_pton(AF_INET, name, &nic->dns) == 1)
                break;
        fclose(f);
    }
}

int win_select_adapter(const char *name, NIC_STRUCT *nic)
{
    struct ifaddrs *list;
    if (getifaddrs(&list))
        return -1;
    memset(nic, 0, sizeof(*nic));
    for (struct ifaddrs *a = list; a; a = a->ifa_next) {
        if (!a->ifa_addr || strcmp(name, a->ifa_name))
            continue;
        if (a->ifa_addr->sa_family == AF_PACKET) {
            struct sockaddr_ll *ll = (void *)a->ifa_addr;
            if (ll->sll_hatype != ARPHRD_ETHER || ll->sll_halen != 6)
                continue;
            nic->index = ll->sll_ifindex;
            memcpy(nic->nic_MAC, ll->sll_addr, 6);
            snprintf(nic->nic_name, sizeof(nic->nic_name), "%s", name);
        } else if (a->ifa_addr->sa_family == AF_INET && a->ifa_netmask && !nic->ipaddr.s_addr) {
            nic->ipaddr = ((struct sockaddr_in *)a->ifa_addr)->sin_addr;
            nic->netmask = ((struct sockaddr_in *)a->ifa_netmask)->sin_addr;
        }
    }
    freeifaddrs(list);
    if (!nic->index)
        return -1;
    network_info(nic);
    return 0;
}

int win_connected(const NIC_STRUCT *nic)
{
    char path[300];
    if (if_nametoindex(nic->nic_name) != nic->index)
        return 0;
    snprintf(path, sizeof(path), "/sys/class/net/%s/carrier", nic->nic_name);
    FILE *f = fopen(path, "r");
    if (!f)
        return 0;
    int up = fgetc(f) == '1';
    fclose(f);
    return up;
}

Capture *capture_open(const NIC_STRUCT *nic)
{
    Capture *c = calloc(1, sizeof(*c));
    if (!c)
        return NULL;
    struct sockaddr_ll addr = {.sll_family = AF_PACKET, .sll_protocol = htons(ETH_P_PAE),
                               .sll_ifindex = nic->index};
    c->fd = socket(AF_PACKET, SOCK_RAW | SOCK_CLOEXEC, 0);
    struct packet_mreq group = {.mr_ifindex = nic->index, .mr_type = PACKET_MR_MULTICAST,
                                .mr_alen = 6, .mr_address = {1, 0x80, 0xc2, 0, 0, 3}};
    if (c->fd < 0 || bind(c->fd, (void *)&addr, sizeof(addr)) ||
        setsockopt(c->fd, SOL_PACKET, PACKET_ADD_MEMBERSHIP, &group, sizeof(group))) {
        capture_close(c);
        return NULL;
    }
    return c;
}

void capture_close(Capture *c)
{
    if (c) {
        if (c->fd >= 0)
            close(c->fd);
        free(c);
    }
}

int capture_next(Capture *c, const uint8_t **frame, size_t *length)
{
    struct pollfd p = {.fd = c->fd, .events = POLLIN};
    int ready = poll(&p, 1, 100);
    if (ready <= 0)
        return ready < 0 && errno != EINTR ? -1 : 0;
    ssize_t n = recv(c->fd, c->frame, sizeof(c->frame), MSG_DONTWAIT);
    if (n < 0)
        return errno == EINTR || errno == EAGAIN ? 0 : -1;
    *frame = c->frame;
    *length = n;
    return 1;
}

int capture_send(Capture *c, const uint8_t *frame, size_t length)
{
    return send(c->fd, frame, length, 0) == (ssize_t)length ? 0 : -1;
}
