#ifndef JMU_WINDOWS_CAPTURE_H
#define JMU_WINDOWS_CAPTURE_H

#include "adapter.h"

typedef struct Capture Capture;
Capture *capture_open(const NIC_STRUCT *nic);
void capture_close(Capture *pcap);
/* 1 = frame (borrowed until the next read or close), 0 = timeout, -1 = error. */
int capture_next(Capture *pcap, const uint8_t **frame, size_t *length);
int capture_send(Capture *pcap, const uint8_t *frame, size_t length);

#endif
