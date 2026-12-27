/* Direct3D 8 and 9 can't share a file: their headers name the same things. */
#ifndef FRAMEPACE_H
#define FRAMEPACE_H
#include <windows.h>

#define MOST_FRAMES 4000
extern double called[MOST_FRAMES];
double framepace_clock(void);

HRESULT start_d3d9(HWND window);
HRESULT present_d3d9(UINT sync, int frame);
HRESULT start_d3d8(HWND window);
HRESULT present_d3d8(UINT sync, int frame);
#endif
