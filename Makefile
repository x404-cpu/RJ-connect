SRC := native/jmusupplicant/src
FILES := $(SRC)/construct_eap_frames.c $(SRC)/windows/auth.c $(SRC)/windows/jmu.c \
         $(wildcard $(SRC)/mentohust_encryption/*.c $(SRC)/linux/*.c)
CFLAGS ?= -O2 -Wall -Wextra

build/rj-connect: $(FILES) $(wildcard $(SRC)/*.h $(SRC)/*/*.h)
	mkdir -p build
	$(CC) $(CPPFLAGS) $(CFLAGS) -std=c11 -D_DEFAULT_SOURCE -fno-strict-aliasing $(FILES) $(LDFLAGS) -o $@

.PHONY: test
test: build/rj-connect
	$(CC) $(CPPFLAGS) $(CFLAGS) -std=c11 -D_DEFAULT_SOURCE -fno-strict-aliasing -I$(SRC) \
	    $(filter-out $(SRC)/linux/% $(SRC)/windows/jmu.c,$(FILES)) \
	    $(SRC)/../tests/windows_auth.c $(LDFLAGS) -o build/test-auth
	./build/test-auth
	$(CC) $(CPPFLAGS) $(CFLAGS) -std=c11 -D_DEFAULT_SOURCE -fno-strict-aliasing -I$(SRC) \
	    $(SRC)/construct_eap_frames.c $(SRC)/mentohust_encryption/*.c \
	    $(SRC)/../tests/windows_frames.c $(LDFLAGS) -o build/test-frames
	./build/test-frames
