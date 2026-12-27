/* A small window that never takes the focus: created, painted, read back,
 * moved and closed. */
#include "lab.h"

#define SIZE 240
static int paints, moves, sizes, timers;
static double first_paint;
static const COLORREF colors[4] = {RGB(200, 40, 40), RGB(40, 160, 60), RGB(50, 80, 200), RGB(220, 180, 40)};

static void draw(HDC dc) {
  for (int i = 0; i < 4; i++) {
    RECT tile = {i % 2 * SIZE / 2, i / 2 * SIZE / 2, (i % 2 + 1) * SIZE / 2, (i / 2 + 1) * SIZE / 2};
    HBRUSH brush = CreateSolidBrush(colors[i]);
    FillRect(dc, &tile, brush);
    DeleteObject(brush);
  }
}

static LRESULT CALLBACK procedure(HWND window, UINT message, WPARAM w, LPARAM l) {
  switch (message) {
    case WM_PAINT: {
      PAINTSTRUCT paint;
      draw(BeginPaint(window, &paint));
      EndPaint(window, &paint);
      if (!paints++) first_paint = lab_us();
      return 0;
    }
    case WM_MOVE: moves++; return 0;
    case WM_SIZE: sizes++; return 0;
    case WM_TIMER: timers++; return 0;
    case WM_MOUSEACTIVATE: return MA_NOACTIVATE;
    case WM_DESTROY: PostQuitMessage(9); return 0;
  }
  return DefWindowProcW(window, message, w, l);
}

int main(int argc, char **argv) {
  lab_begin("window", argc, argv);
  WNDCLASSW class = {.lpfnWndProc = procedure, .hInstance = GetModuleHandleW(NULL), .lpszClassName = L"HydraLab"};
  double start = lab_us();
  int registered = RegisterClassW(&class) != 0;
  HWND window = CreateWindowExW(WS_EX_NOACTIVATE, L"HydraLab", L"Hydra lab", WS_POPUP, 40, 80, SIZE, SIZE, NULL, NULL, class.hInstance, NULL);
  double created = lab_us();
  if (!lab_check("create", registered && window, "1", "%d", registered && window)) return lab_end();
  ShowWindow(window, SW_SHOWNOACTIVATE);
  UpdateWindow(window);
  lab_metric("create_window_ms", (created - start) / 1000, "ms", "lower");
  lab_metric("first_paint_ms", (first_paint - start) / 1000, "ms", "lower");
  lab_check("painted", paints >= 1, "1", "%d", paints >= 1);

  RECT client;
  GetClientRect(window, &client);
  lab_check("client_size", client.right == SIZE && client.bottom == SIZE, "240x240", "%ldx%ld", client.right, client.bottom);
  HDC dc = GetDC(window);
  int right = 0;
  for (int i = 0; i < 4; i++) right += GetPixel(dc, SIZE / 4 + i % 2 * SIZE / 2, SIZE / 4 + i / 2 * SIZE / 2) == colors[i];
  lab_check("pixels", right == 4, "4", "%d", right);
  int frames = 100;
  start = lab_us();
  for (int i = 0; i < frames; i++) draw(dc), GdiFlush();
  lab_metric("gdi_redraw_us", (lab_us() - start) / frames, "us", "lower");
  ReleaseDC(window, dc);

  SetWindowPos(window, NULL, 60, 100, SIZE, SIZE + 20, SWP_NOACTIVATE | SWP_NOZORDER);
  MSG message;
  int received = 0;
  start = lab_us();
  PostMessageW(window, WM_APP, 0, 0);
  while (received < 2000 && lab_us() - start < 20e6) {
    if (!PeekMessageW(&message, NULL, 0, 0, PM_REMOVE)) continue;
    if (message.message == WM_APP && ++received < 2000) PostMessageW(window, WM_APP, 0, 0);
    DispatchMessageW(&message);
  }
  lab_metric("message_us", (lab_us() - start) / 2000, "us", "lower");
  lab_check("messages", received == 2000, "2000", "%d", received);

  /* Timers wait behind every other message, so they get a quiet queue. */
  int hold_ms = lab_full ? 1500 : 500;
  SetTimer(window, 1, 50, NULL);
  start = lab_us();
  while (lab_us() - start < hold_ms * 1000.0) {
    while (PeekMessageW(&message, NULL, 0, 0, PM_REMOVE)) DispatchMessageW(&message);
    Sleep(1);
  }
  int expected_timers = hold_ms / 50;
  lab_check("timers", timers > expected_timers / 3 && timers <= expected_timers + 1, "ok", timers > expected_timers / 3 && timers <= expected_timers + 1 ? "ok" : "%d of %d",
            timers, expected_timers);
  lab_check("move_and_size", moves >= 1 && sizes >= 1, "1 1", "%d %d", moves >= 1, sizes >= 1);
  DestroyWindow(window);
  int code = -1;
  while (GetMessageW(&message, NULL, 0, 0) > 0) DispatchMessageW(&message);
  code = (int)message.wParam;
  lab_check("quit_code", code == 9, "9", "%d", code);
  return lab_end();
}
