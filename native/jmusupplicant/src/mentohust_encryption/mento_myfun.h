#ifndef MENTO_MYFUN_
#define MENTO_MYFUN_

#include <stdint.h>

typedef struct { uint32_t key, number; } EchoState;
void getEchoKey(EchoState *state, const uint8_t *capBuf);
void fillEchoPacket(EchoState *state, uint8_t *echoBuf);
/* IPv4 arguments are already in network byte order. */
void encodeNetwork(uint8_t out[23], uint32_t ip, uint32_t mask,
                   uint32_t gateway, uint32_t dns);

#endif
