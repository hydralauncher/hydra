/* Work for disk-cache.py: runs a thousand small functions and prints a sum that any wrong translation changes.
 * MARK is in the code of one of them, so that a changed copy of the program can stand in for an updated game. */
#include <stdio.h>
#include <windows.h>
#define MARK 0x11223344u

typedef unsigned (*func)(unsigned);
#define F(n) __attribute__((noinline)) static unsigned f##n(unsigned x) { \
    volatile double d = (double)(x & 1023) + 1##n; \
    for (unsigned i = 0; i < 1##n % 7; i++) x = (x << (1##n % 13 + 1) | x >> 19) ^ 1##n; \
    return x % 3 ? x + (unsigned)(d * 1.5) : x * 1##n; }
#define A(n) F(n##0) F(n##1) F(n##2) F(n##3) F(n##4) F(n##5) F(n##6) F(n##7) F(n##8) F(n##9)
#define B(n) A(n##0) A(n##1) A(n##2) A(n##3) A(n##4) A(n##5) A(n##6) A(n##7) A(n##8) A(n##9)
B(0) B(1) B(2) B(3) B(4) B(5) B(6) B(7) B(8) B(9)
#undef F
#define F(n) f##n,
static func table[] = { B(0) B(1) B(2) B(3) B(4) B(5) B(6) B(7) B(8) B(9) };

__attribute__((noinline)) static unsigned mark(void) { return MARK; }

int main(int argc, char **argv)
{
    unsigned x = 1;
    Sleep(argc > 2 ? atoi(argv[2]) : 0); /* time for the test to damage the cache */
    for (int round = 0; round < 3; round++)
        for (unsigned i = 0; i < sizeof(table) / sizeof(*table); i++) x = table[i](x);
    Sleep(argc > 1 ? atoi(argv[1]) : 0); /* time for FEX to write its blocks */
    printf("sum %08x mark %08x\n", x, mark());
    return 0;
}
