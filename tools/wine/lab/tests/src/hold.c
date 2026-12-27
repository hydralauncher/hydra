/* Keeps a prefix's services up between programs, and ends with its stdin. The
 * time until it says it is ready is the runner's cold start. */
#include "lab.h"

int main(void) {
  char byte;
  DWORD got;
  lab_line("@lab ready");
  while (ReadFile(GetStdHandle(STD_INPUT_HANDLE), &byte, 1, &got, NULL) && got) {}
  return 0;
}
