#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdint.h>

extern int survey_run(uint64_t seed);
static volatile LONG stopped;

static BOOL WINAPI interrupt(DWORD event) {
    if (event != CTRL_C_EVENT && event != CTRL_BREAK_EVENT) return FALSE;
    InterlockedExchange(&stopped, 1);
    return TRUE;
}

static void message(const char *text) {
    DWORD written;
    WriteFile(GetStdHandle(STD_ERROR_HANDLE), text, lstrlenA(text), &written, NULL);
}

int host_interrupted(void) { return stopped != 0; }
uint32_t host_millis(void) { return GetTickCount(); }
void *host_alloc(size_t size) { return HeapAlloc(GetProcessHeap(), 0, size); }
void host_free(void *ptr) { HeapFree(GetProcessHeap(), 0, ptr); }
void host_abort(void) { message("Survey failed.\r\n"); ExitProcess(1); }

int host_save(const char *data, size_t size) {
    HANDLE file = CreateFileA("results.jsn", GENERIC_WRITE, 0, NULL,
                              CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE) return 1;
    DWORD written = 0;
    BOOL ok = WriteFile(file, data, size, &written, NULL);
    return !CloseHandle(file) || !ok || written != size;
}

void survey_start(void) {
    FILETIME clock;
    LARGE_INTEGER counter = {0};
    GetSystemTimeAsFileTime(&clock);
    QueryPerformanceCounter(&counter);
    uint64_t seed = ((uint64_t)clock.dwHighDateTime << 32) | clock.dwLowDateTime;
    seed ^= (uint64_t)counter.QuadPart ^ GetCurrentProcessId();
    if (!SetConsoleCtrlHandler(interrupt, TRUE)) ExitProcess(1);
    message("Running x87-survey for up to 12 hours. Press Ctrl-C to finish early.\r\n");
    int status = survey_run(seed);
    message(status ? "Could not write results.jsn.\r\n" : "Saved results.jsn.\r\n");
    ExitProcess(status);
}
