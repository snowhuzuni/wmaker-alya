/* A Windows game as Wine shows it: a borderless window over one monitor. argv: monitor number, file with commands (numbers). */
#include <windows.h>
#include <stdio.h>
static RECT r[8]; static int n;
static BOOL CALLBACK mon(HMONITOR m, HDC d, LPRECT q, LPARAM l) { r[n++] = *q; return n < 8; }
static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l) { if (m == WM_DESTROY) PostQuitMessage(0); return DefWindowProcA(h, m, w, l); }
static void go(HWND h, int i, int show) { SetWindowPos(h, HWND_TOP, r[i].left, r[i].top, r[i].right - r[i].left, r[i].bottom - r[i].top, SWP_FRAMECHANGED | (show ? SWP_SHOWWINDOW : 0)); }
int main(int c, char **v) {
    WNDCLASSA k = {0}; MSG m; int done = 0;
    k.lpfnWndProc = proc; k.lpszClassName = "spiel"; k.hInstance = GetModuleHandleA(0); k.hbrBackground = CreateSolidBrush(RGB(204, 32, 32)); RegisterClassA(&k);
    EnumDisplayMonitors(0, 0, mon, 0);
    for (int i = 0; i < n; i++) printf("monitor %d: %ld,%ld %ld,%ld\n", i, r[i].left, r[i].top, r[i].right, r[i].bottom);
    fflush(stdout);
    HWND h = CreateWindowExA(0, "spiel", "spiel", WS_POPUP, 0, 0, 640, 480, 0, 0, k.hInstance, 0);
    go(h, atoi(v[1]), 1);
    for (;;) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) { if (m.message == WM_QUIT) return 0; DispatchMessageA(&m); }
        FILE *f = fopen(v[2], "r"); int x, i = 0;
        if (f) { while (fscanf(f, "%d", &x) == 1) if (i++ == done) { done++; go(h, x, 0); } fclose(f); }
        Sleep(50);
    }
}
