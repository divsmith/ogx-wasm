// Serial test program. A retail Xbox has no serial port; a debug kit has an
// LPC47M157 Super-I/O, which xemu (-device lpc47m157) and our machine model.
// The program sets up COM1 itself, then checks the hard disk through the kernel.
#include <hal/debug.h>
#include <hal/video.h>
#include <nxdk/mount.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>
#include <windows.h>
#include <xboxkrnl/xboxkrnl.h>

#define COM1 0x3f8
#define TEST_FILE "E:\\xbox-emu-serial.tmp"

static int failures;
static unsigned char pattern[40000], readback[sizeof(pattern)];

static void out8(unsigned short port, unsigned char v)
{
    __asm__ volatile("outb %0, %1" : : "a"(v), "Nd"(port));
}

static unsigned char in8(unsigned short port)
{
    unsigned char v;
    __asm__ volatile("inb %1, %0" : "=a"(v) : "Nd"(port));
    return v;
}

static void config(unsigned char index, unsigned char v)
{
    out8(0x2e, index);
    out8(0x2f, v);
}

static void serial_init(void)
{
    out8(0x2e, 0x55); // enter configuration
    config(0x07, 4);  // logical device 4: serial port 1
    config(0x60, COM1 >> 8);
    config(0x61, COM1 & 0xff);
    config(0x30, 1); // activate
    out8(0x2e, 0xaa);
    out8(COM1 + 1, 0);    // no interrupts
    out8(COM1 + 3, 0x80); // divisor latch: 115200 baud
    out8(COM1 + 0, 1);
    out8(COM1 + 1, 0);
    out8(COM1 + 3, 0x03); // 8N1
}

static void print(const char *format, ...)
{
    char line[256];
    va_list args;
    va_start(args, format);
    vsnprintf(line, sizeof(line), format, args);
    va_end(args);
    debugPrint("%s", line);
    for (const char *c = line; *c; c++) {
        // Bounded, so that a missing port cannot hang the program.
        for (int i = 0; i < 100000 && !(in8(COM1 + 5) & 0x20); i++) {
        }
        out8(COM1, *c);
    }
}

static void check(const char *name, int ok)
{
    print("%s: %s\n", name, ok ? "ok" : "FAILED");
    failures += !ok;
}

static void check_disk(void)
{
    DWORD n = 0;
    char magic[4] = {0};
    check("mount C", nxMountDrive('C', "\\Device\\Harddisk0\\Partition2\\"));
    HANDLE f = CreateFile("C:\\xboxdash.xbe", GENERIC_READ, FILE_SHARE_READ, NULL,
                          OPEN_EXISTING, 0, NULL);
    check("open C:\\xboxdash.xbe", f != INVALID_HANDLE_VALUE);
    if (f != INVALID_HANDLE_VALUE) {
        check("read its header",
              ReadFile(f, magic, 4, &n, NULL) && n == 4 && !memcmp(magic, "XBEH", 4));
        print("size %lu\n", GetFileSize(f, NULL));
        CloseHandle(f);
    }

    check("mount E", nxMountDrive('E', "\\Device\\Harddisk0\\Partition1\\"));
    for (unsigned i = 0; i < sizeof(pattern); i++)
        pattern[i] = (unsigned char)(i * 7 + (i >> 8));
    f = CreateFile(TEST_FILE, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    check("create a file on E", f != INVALID_HANDLE_VALUE);
    if (f == INVALID_HANDLE_VALUE)
        return;
    check("write it", WriteFile(f, pattern, sizeof(pattern), &n, NULL) && n == sizeof(pattern));
    IO_STATUS_BLOCK status;
    check("flush it", NT_SUCCESS(NtFlushBuffersFile(f, &status)));
    CloseHandle(f);
    f = CreateFile(TEST_FILE, GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
    check("open it again", f != INVALID_HANDLE_VALUE);
    if (f != INVALID_HANDLE_VALUE) {
        check("read it back", ReadFile(f, readback, sizeof(readback), &n, NULL) &&
                                  n == sizeof(readback) &&
                                  !memcmp(pattern, readback, sizeof(pattern)));
        CloseHandle(f);
    }
    check("delete it", DeleteFile(TEST_FILE));
}

int main(void)
{
    XVideoSetMode(640, 480, 32, REFRESH_DEFAULT);
    serial_init();
    print("xbox-emu serial test\n");
    check_disk();
    DWORD start = GetTickCount();
    Sleep(100);
    DWORD slept = GetTickCount() - start;
    check("Sleep(100) takes 99 to 150 ms", slept >= 99 && slept <= 150);
    print("done: %d failures\n", failures);
    for (;;)
        Sleep(1000);
}
