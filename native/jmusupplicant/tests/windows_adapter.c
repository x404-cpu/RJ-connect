#include <assert.h>
#include "windows/adapter.h"

int main(void)
{
    NIC_STRUCT nic = {0};
    struct sockaddr_in local = {0}, leased = {0};
    IP_ADAPTER_UNICAST_ADDRESS a = {0}, b = {0};
    local.sin_family = leased.sin_family = AF_INET;
    local.sin_addr.s_addr = htonl(0xa9fe0102UL);
    leased.sin_addr.s_addr = htonl(0x0a010203UL);
    a.Address.lpSockaddr = (SOCKADDR *)&local;
    a.Address.iSockaddrLength = sizeof(local);
    a.DadState = IpDadStatePreferred;
    a.OnLinkPrefixLength = 16;
    b = a;
    b.Address.lpSockaddr = (SOCKADDR *)&leased;
    b.OnLinkPrefixLength = 24;
    a.Next = &b;
    win_auth_ipv4(&a, &nic);
    assert(nic.ipaddr.s_addr == leased.sin_addr.s_addr);
    assert(nic.netmask.s_addr == htonl(0xffffff00UL));
    b.DadState = IpDadStateTentative;
    win_auth_ipv4(&a, &nic);
    assert(!nic.ipaddr.s_addr && !nic.netmask.s_addr);
    return 0;
}
