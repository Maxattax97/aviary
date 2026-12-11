/* Test-only realtime clock override; monotonic time and service time stay real. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

int clock_gettime(clockid_t clock_id, struct timespec *result) {
    static int (*real_clock_gettime)(clockid_t, struct timespec *);
    if (!real_clock_gettime) {
        real_clock_gettime = dlsym(RTLD_NEXT, "clock_gettime");
    }
    if (clock_id == CLOCK_REALTIME) {
        const char *path = getenv("AVIARY_TEST_REALTIME_FILE");
        if (path) {
            FILE *file = fopen(path, "r");
            if (file) {
                long long seconds;
                int count = fscanf(file, "%lld", &seconds);
                fclose(file);
                if (count == 1) {
                    result->tv_sec = (time_t)seconds;
                    result->tv_nsec = 0;
                    return 0;
                }
            }
        }
    }
    return real_clock_gettime(clock_id, result);
}
