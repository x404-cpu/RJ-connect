#ifndef JMU_WINDOWS_ADAPTER_H
#define JMU_WINDOWS_ADAPTER_H

#include "../init.h"

#ifdef _WIN32
void win_auth_ipv4(const IP_ADAPTER_UNICAST_ADDRESS *first, NIC_STRUCT *out);
#endif
int win_select_adapter(const char *guid, NIC_STRUCT *out);
int win_connected(const NIC_STRUCT *nic);

#endif
