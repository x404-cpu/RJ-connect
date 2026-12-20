#ifndef JMU_INIT_H
#define JMU_INIT_H

#include <stdint.h>
#include <string.h>
#ifdef _WIN32
#include <winsock2.h>
#include <ws2tcpip.h>
#include <iphlpapi.h>
#else
#include <arpa/inet.h>
typedef uint64_t ULONGLONG;
#define SecureZeroMemory explicit_bzero
#endif

#define ACCOUNT_SIZE 65
#define SERVICE_NAME_LENGTH 32

typedef struct {
    char nic_name[256];
    uint8_t nic_MAC[6];
    struct in_addr ipaddr;
    struct in_addr netmask;
    struct in_addr gateway;
    struct in_addr dns;
#ifdef _WIN32
    NET_LUID luid;
#else
    unsigned index;
#endif
} NIC_STRUCT;

typedef struct {
    uint8_t username[ACCOUNT_SIZE], password[ACCOUNT_SIZE];
    unsigned int username_length, password_length;
    uint8_t service_name[SERVICE_NAME_LENGTH];
} Credentials;

/* Service names are in code page 936 on the wire. */
static const uint8_t SERVICE_EDUCATION[] = {0xd0, 0xa3, 0xd4, 0xb0, 0xcd, 0xf8};
static const uint8_t SERVICE_CHINA_UNICOM[] = {0xc1, 0xaa, 0xcd, 0xa8};
static const uint8_t SERVICE_CHINA_MOBILE[] = {0xd2, 0xc6, 0xb6, 0xaf};
static const uint8_t SERVICE_CHINA_TELECOM[] = {0xb5, 0xe7, 0xd0, 0xc5};

#endif
