#ifndef JMU_WINDOWS_AUTH_H
#define JMU_WINDOWS_AUTH_H

#include "capture.h"
#include "jmu.h"
#include "../construct_eap_frames.h"

int run_session(Session *s, Capture *pcap, jmu_callback callback, void *context);
ULONGLONG session_time(void);

#endif
