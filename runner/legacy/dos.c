#include <cpuid.h>
#include <fcntl.h>
#include <go32.h>
#include <io.h>
#include <pc.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <sys/exceptn.h>
#include <sys/farptr.h>
#include <sys/time.h>

extern int survey_run(uint64_t seed);
unsigned _stklen = 512 * 1024;
static int stopped, binary_output;

// Ctrl-C is read from the BIOS keyboard buffer. DOS would otherwise take it
// from the buffer while checking during output, and DJGPP's own Ctrl-C
// signal crashes inside a Windows DOS box and never fires in DOSBox.
// Ctrl-Break has its own DJGPP counter.
int host_interrupted(void) {
    while (kbhit()) {
        if (getkey() == 3) stopped = 1;
    }
    if (_go32_was_ctrl_break_hit()) stopped = 1;
    return stopped;
}

void *host_alloc(size_t size) { return malloc(size); }
void host_free(void *ptr) { free(ptr); }
void host_abort(void) { fputs("Survey failed.\n", stderr); exit(1); }

// uclock() reads the timer chip, which Windows virtualizes badly for DOS
// programs. The BIOS tick count, 18.2 per second, works everywhere.
#define TICKS_PER_DAY 0x1800B0UL
static uint32_t last_tick, days;

uint32_t host_millis(void) {
    uint32_t tick = _farpeekl(_dos_ds, 0x46C);
    if (tick < last_tick) {
        // The count restarts at midnight. Ignore any small step back.
        if (last_tick - tick < TICKS_PER_DAY / 2) tick = last_tick;
        else days++;
    }
    last_tick = tick;
    uint64_t ticks = (uint64_t)days * TICKS_PER_DAY + tick;
    return ticks * 65536 * 1000 / 1193180;
}

int host_save(const char *data, size_t size) {
    FILE *file = fopen("results.jsn", "wb");
    if (!file) return 1;
    size_t written = fwrite(data, 1, size, file);
    return fclose(file) != 0 || written != size;
}

// In binary mode DOS doesn't check for Ctrl-C while writing to the console,
// and doesn't translate line endings either.
void host_print(const char *text, size_t size) {
    if (!binary_output) {
        fwrite(text, 1, size, stdout);
        fflush(stdout);
        return;
    }
    size_t start = 0;
    for (size_t i = 0; i < size; i++) {
        if (text[i] != '\n') continue;
        write(STDOUT_FILENO, text + start, i - start);
        write(STDOUT_FILENO, "\r\n", 2);
        start = i + 1;
    }
    write(STDOUT_FILENO, text + start, size - start);
}

// The console's raw setting is shared with the shell that started the
// program, so it has to be put back.
static void restore_output(void) { setmode(STDOUT_FILENO, O_TEXT); }

int main(void) {
    short info = _get_dev_info(STDOUT_FILENO);
    if (setmode(STDOUT_FILENO, O_BINARY) != -1) {
        binary_output = 1;
        // Leave a console that was already raw as it was.
        if (info == -1 || !(info & 0x20)) atexit(restore_output);
    }
    __djgpp_set_ctrl_c(0);
    _go32_want_ctrl_break(1);
    struct timeval now;
    if (gettimeofday(&now, NULL) != 0) return 1;
    uint64_t seed = (uint64_t)now.tv_sec * 1000000 + now.tv_usec;
    unsigned eax, ebx, ecx, edx;
    if (__get_cpuid(1, &eax, &ebx, &ecx, &edx) && (edx & (1u << 4))) {
        seed ^= __builtin_ia32_rdtsc();
    }
    return survey_run(seed);
}
