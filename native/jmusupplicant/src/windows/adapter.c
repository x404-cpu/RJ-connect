#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0601
#endif
#include <winsock2.h>
#include <ws2tcpip.h>
#include <iphlpapi.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "adapter.h"

#define NPF_PREFIX "\\Device\\NPF_"

static IP_ADAPTER_ADDRESSES *read_adapters(void)
{
    const ULONG flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_INCLUDE_ALL_INTERFACES |
                        GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    ULONG size = 15 * 1024;
    ULONG result = ERROR_BUFFER_OVERFLOW;
    /* Windows can change the required buffer size while adapters come and go. */
    for (int attempt = 0; attempt < 3 && result == ERROR_BUFFER_OVERFLOW; ++attempt) {
        IP_ADAPTER_ADDRESSES *list = malloc(size);
        if (!list) {
            result = ERROR_NOT_ENOUGH_MEMORY;
            break;
        }
        result = GetAdaptersAddresses(AF_INET, flags, NULL, list, &size);
        if (result == NO_ERROR)
            return list;
        free(list);
    }

    return NULL;
}

/* Virtual switches and VPNs can also report IF_TYPE_ETHERNET_CSMACD. */
static int is_wired(const IP_ADAPTER_ADDRESSES *a)
{
    MIB_IF_ROW2 row = {0};
    if (a->IfType != IF_TYPE_ETHERNET_CSMACD || a->PhysicalAddressLength != 6)
        return 0;
    row.InterfaceLuid = a->Luid;
    return GetIfEntry2(&row) == NO_ERROR &&
           row.InterfaceAndOperStatusFlags.HardwareInterface &&
           !row.InterfaceAndOperStatusFlags.FilterInterface;
}

static int ipv4(SOCKET_ADDRESS address, struct in_addr *ip)
{
    if (!address.lpSockaddr || address.iSockaddrLength < (int)sizeof(struct sockaddr_in) ||
        address.lpSockaddr->sa_family != AF_INET)
        return 0;
    *ip = ((const struct sockaddr_in *)address.lpSockaddr)->sin_addr;
    return 1;
}

void win_auth_ipv4(const IP_ADAPTER_UNICAST_ADDRESS *first, NIC_STRUCT *out)
{
    out->ipaddr.s_addr = out->netmask.s_addr = 0;
    /* A wired 802.1X port may not receive an IPv4 address until after login. */
    for (const IP_ADAPTER_UNICAST_ADDRESS *u = first; u; u = u->Next) {
        struct in_addr candidate;
        if (u->DadState == IpDadStatePreferred && u->OnLinkPrefixLength <= 32 &&
            ipv4(u->Address, &candidate) && candidate.s_addr != 0 &&
            (ntohl(candidate.s_addr) & 0xffff0000UL) != 0xa9fe0000UL) {
            out->ipaddr = candidate;
            ConvertLengthToIpv4Mask(u->OnLinkPrefixLength, &out->netmask.s_addr);
            break;
        }
    }
}

static int fill_adapter(const IP_ADAPTER_ADDRESSES *a, NIC_STRUCT *out)
{
    memset(out, 0, sizeof(*out));
    int n = snprintf(out->nic_name, sizeof(out->nic_name), NPF_PREFIX "%s", a->AdapterName);
    if (n < 0 || (size_t)n >= sizeof(out->nic_name))
        return -1;
    memcpy(out->nic_MAC, a->PhysicalAddress, sizeof(out->nic_MAC));
    win_auth_ipv4(a->FirstUnicastAddress, out);
    for (IP_ADAPTER_GATEWAY_ADDRESS *g = a->FirstGatewayAddress; g; g = g->Next)
        if (ipv4(g->Address, &out->gateway))
            break;
    for (IP_ADAPTER_DNS_SERVER_ADDRESS *d = a->FirstDnsServerAddress; d; d = d->Next)
        if (ipv4(d->Address, &out->dns))
            break;

    out->luid = a->Luid;
    return 0;
}

int win_select_adapter(const char *guid, NIC_STRUCT *out)
{
    IP_ADAPTER_ADDRESSES *list = read_adapters();
    int result = -1;
    for (const IP_ADAPTER_ADDRESSES *a = list; a; a = a->Next) {
        if (a->AdapterName && !_stricmp(guid, a->AdapterName) &&
            a->OperStatus == IfOperStatusUp && is_wired(a)) {
            result = fill_adapter(a, out);
            break;
        }
    }
    free(list);
    return result;
}

int win_connected(const NIC_STRUCT *nic)
{
    MIB_IF_ROW2 row = {0};
    row.InterfaceLuid = nic->luid;
    return GetIfEntry2(&row) == NO_ERROR && row.OperStatus == IfOperStatusUp &&
           row.MediaConnectState != MediaConnectStateDisconnected;
}
