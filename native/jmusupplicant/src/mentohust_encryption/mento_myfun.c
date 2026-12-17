#include "mento_myfun.h"
#include <string.h>
#ifdef _WIN32
#include <winsock2.h>
#else
#include <arpa/inet.h>
#endif

static uint8_t encode(uint8_t base);
/* Ruijie Connect: keep the echo sequence local to the session. */

void fillEchoPacket(EchoState *state, uint8_t *echoBuf)
{
  int i;
  uint32_t dd1=htonl(state->key + state->number), dd2=htonl(state->number);
  uint8_t *bt1=(uint8_t *)&dd1, *bt2=(uint8_t *)&dd2;
  state->number++;
  for (i=0; i<4; i++) {
    echoBuf[0x18+i] = encode(bt1[i]);
    echoBuf[0x22+i] = encode(bt2[i]);
  }

  return;
}

void getEchoKey(EchoState *state, const uint8_t *capBuf)
{
  int i, offset = 0x1c+capBuf[0x1b]+0x69+24;	/* 通过比较了大量抓包，通用的提取点就是这样的 */
  uint8_t *base = (uint8_t *)&state->key;
  state->number = 0x0000102B;
  memcpy(&state->key, capBuf + offset, sizeof(state->key));
  state->key = ntohl(state->key);
  for (i=0; i<4; i++)
    base[i] = encode(base[i]);

  return;
}

static uint8_t encode(uint8_t base)	/* 算法，将一个字节的8位颠倒并取反 */
{
  uint8_t result = 0;
  int i;
  for (i=0; i<8; i++) {
    result <<= 1;
    result |= base&0x01;
    base >>= 1;
  }

  return ~result;
}

void encodeNetwork(uint8_t out[23], uint32_t ip, uint32_t mask,
                   uint32_t gateway, uint32_t dns)
{
  uint8_t data[23] = {0, 0, 0x13, 0x11, 0};
  memcpy(data + 5, &ip, 4);
  memcpy(data + 9, &mask, 4);
  memcpy(data + 13, &gateway, 4);
  memcpy(data + 17, &dns, 4);
  /* CRC-16/XMODEM over the unencoded vendor prefix and network settings. */
  uint16_t crc = 0;
  for (unsigned int i = 0; i < 21; ++i) {
    crc ^= (uint16_t)data[i] << 8;
    for (int bit = 0; bit < 8; ++bit)
      crc = (uint16_t)((crc << 1) ^ ((crc & 0x8000) ? 0x1021 : 0));
  }
  data[21] = (uint8_t)(crc >> 8);
  data[22] = (uint8_t)crc;
  for (unsigned int i = 0; i < sizeof(data); ++i)
    out[i] = encode(data[i]);
}
