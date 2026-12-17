#ifndef MENTOHUSTV4_
#define MENTOHUSTV4_

#include "../init.h"

void computeV4(uint8_t out[128], const uint8_t src[16]);
void computePwd(uint8_t out[16], Credentials *credentials, const uint8_t challenge[16]);
void checkPass(uint8_t out[16], Credentials *credentials, uint8_t id, const uint8_t challenge[16]);

#endif
