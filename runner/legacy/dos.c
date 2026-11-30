#include <cpuid.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <sys/time.h>

extern int survey_run(uint64_t seed);
unsigned _stklen = 512 * 1024;
static volatile sig_atomic_t stopped;

static void interrupt(int sig) { (void)sig; stopped = 1; }
int host_interrupted(void) { return stopped; }
void *host_alloc(size_t size) { return malloc(size); }
void host_free(void *ptr) { free(ptr); }
void host_abort(void) { fputs("Survey failed.\n", stderr); exit(1); }

uint32_t host_millis(void) {
    return (uint64_t)uclock() * 1000 / UCLOCKS_PER_SEC;
}

int host_save(const char *data, size_t size) {
    FILE *file = fopen("results.jsn", "wb");
    if (!file) return 1;
    size_t written = fwrite(data, 1, size, file);
    return fclose(file) != 0 || written != size;
}

int main(void) {
    if (signal(SIGINT, interrupt) == SIG_ERR) return 1;
    struct timeval now;
    if (gettimeofday(&now, NULL) != 0) return 1;
    uint64_t seed = (uint64_t)now.tv_sec * 1000000 + now.tv_usec;
    unsigned eax, ebx, ecx, edx;
    if (__get_cpuid(1, &eax, &ebx, &ecx, &edx) && (edx & (1u << 4))) {
        seed ^= __builtin_ia32_rdtsc();
    }
    puts("Running x87-survey for up to 12 hours. Press Ctrl-C to finish early.");
    int status = survey_run(seed);
    puts(status ? "Could not write results.jsn." : "Saved results.jsn.");
    return status;
}
