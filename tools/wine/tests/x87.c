/* x87 instructions that FEX hands to its own C++ code: each must leave every general
 * register and xmm0-15 as they were, and give the right value. */
#include <windows.h>
#include <math.h>
#include <stdio.h>

struct regs { unsigned long long g[14]; double x[16][2]; };
static const char *names[14] = { "rbx","rbp","rsi","rdi","r8","r9","r10","r11","r12","r13","r14","r15","rcx","rdx" };
__attribute__((used)) struct regs in, out;
__attribute__((used)) double a = 0.75, b = 2.5, r, r2;
static int fails;

/* Loads all registers from `in`, runs the instruction, stores them all in `out`. */
#define TEST(name, code) \
__attribute__((naked, noinline)) static void run_##name(void) { __asm__( \
  "push %rbx; push %rbp; push %rsi; push %rdi; push %r12; push %r13; push %r14; push %r15; sub $168, %rsp\n" \
  "movaps %xmm6,(%rsp); movaps %xmm7,16(%rsp); movaps %xmm8,32(%rsp); movaps %xmm9,48(%rsp); movaps %xmm10,64(%rsp)\n" \
  "movaps %xmm11,80(%rsp); movaps %xmm12,96(%rsp); movaps %xmm13,112(%rsp); movaps %xmm14,128(%rsp); movaps %xmm15,144(%rsp)\n" \
  "lea in(%rip), %rax\n" LOADS "fninit; fldl b(%rip); fldl a(%rip)\n" code "\n" \
  "lea out(%rip), %rax\n" STORES \
  "fstpl r(%rip); fstpl r2(%rip); fninit\n" \
  "movaps (%rsp),%xmm6; movaps 16(%rsp),%xmm7; movaps 32(%rsp),%xmm8; movaps 48(%rsp),%xmm9; movaps 64(%rsp),%xmm10\n" \
  "movaps 80(%rsp),%xmm11; movaps 96(%rsp),%xmm12; movaps 112(%rsp),%xmm13; movaps 128(%rsp),%xmm14; movaps 144(%rsp),%xmm15\n" \
  "add $168, %rsp; pop %r15; pop %r14; pop %r13; pop %r12; pop %rdi; pop %rsi; pop %rbp; pop %rbx; ret"); }
#define LOADS "movups 112(%rax),%xmm0; movups 128(%rax),%xmm1; movups 144(%rax),%xmm2; movups 160(%rax),%xmm3; movups 176(%rax),%xmm4; movups 192(%rax),%xmm5; movups 208(%rax),%xmm6; movups 224(%rax),%xmm7; movups 240(%rax),%xmm8; movups 256(%rax),%xmm9; movups 272(%rax),%xmm10; movups 288(%rax),%xmm11; movups 304(%rax),%xmm12; movups 320(%rax),%xmm13; movups 336(%rax),%xmm14; movups 352(%rax),%xmm15\n" \
  "mov 0(%rax),%rbx; mov 8(%rax),%rbp; mov 16(%rax),%rsi; mov 24(%rax),%rdi; mov 32(%rax),%r8; mov 40(%rax),%r9; mov 48(%rax),%r10; mov 56(%rax),%r11; mov 64(%rax),%r12; mov 72(%rax),%r13; mov 80(%rax),%r14; mov 88(%rax),%r15; mov 96(%rax),%rcx; mov 104(%rax),%rdx\n"
#define STORES "movups %xmm0,112(%rax); movups %xmm1,128(%rax); movups %xmm2,144(%rax); movups %xmm3,160(%rax); movups %xmm4,176(%rax); movups %xmm5,192(%rax); movups %xmm6,208(%rax); movups %xmm7,224(%rax); movups %xmm8,240(%rax); movups %xmm9,256(%rax); movups %xmm10,272(%rax); movups %xmm11,288(%rax); movups %xmm12,304(%rax); movups %xmm13,320(%rax); movups %xmm14,336(%rax); movups %xmm15,352(%rax)\n" \
  "mov %rbx,0(%rax); mov %rbp,8(%rax); mov %rsi,16(%rax); mov %rdi,24(%rax); mov %r8,32(%rax); mov %r9,40(%rax); mov %r10,48(%rax); mov %r11,56(%rax); mov %r12,64(%rax); mov %r13,72(%rax); mov %r14,80(%rax); mov %r15,88(%rax); mov %rcx,96(%rax); mov %rdx,104(%rax)\n"
TEST(fsincos, "fsincos; fxch; fstp %st(2)")
TEST(fsin, "fsin")
TEST(fcos, "fcos")
TEST(fptan, "fptan; fstp %st(0)")
TEST(fpatan, "fpatan; fld %st(0)")
TEST(fprem, "fprem")
TEST(fprem1, "fxch; fprem1")
TEST(fyl2x, "fyl2x; fld %st(0)")
TEST(f2xm1, "f2xm1")
TEST(fscale, "fscale")
TEST(fsqrt, "fsqrt")
TEST(frndint, "frndint")
TEST(fdiv, "fdiv %st(1), %st")
TEST(fadd, "fadd %st(1), %st")
TEST(fmul, "fmul %st(1), %st")

static void check(const char *name, void (*run)(void), double want, double want2)
{
    int i, n, bad = 0; char what[400] = "";
    for (n = 0; n < 20000 && !bad; n++) {
        for (i = 0; i < 14; i++) in.g[i] = 0x1111111111111111ull * (i + 1) + n;
        for (i = 0; i < 16; i++) { in.x[i][0] = i + 0.5 + n; in.x[i][1] = -i - n; }
        r = r2 = 0; run();
        for (i = 0; i < 14; i++) if (in.g[i] != out.g[i]) { bad = 1; sprintf(what + strlen(what), " %s=%llx", names[i], out.g[i]); }
        for (i = 0; i < 16; i++) if (memcmp(in.x[i], out.x[i], 16)) { bad = 1; sprintf(what + strlen(what), " xmm%d", i); }
        if (!(fabs(r - want) < 1e-12) || !(fabs(r2 - want2) < 1e-12)) { bad = 1; sprintf(what + strlen(what), " value %.17g %.17g, want %.17g %.17g", r, r2, want, want2); }
    }
    printf("%s %-8s%s\n", bad ? "FAIL" : "ok  ", name, bad ? what : ""); fails += bad;
}

int main(void)
{
    check("fsincos", run_fsincos, cos(a), sin(a));
    check("fsin", run_fsin, sin(a), b);
    check("fcos", run_fcos, cos(a), b);
    check("fptan", run_fptan, tan(a), b);
    check("fpatan", run_fpatan, atan2(b, a), atan2(b, a));
    check("fprem", run_fprem, fmod(a, b), b);
    check("fprem1", run_fprem1, remainder(b, a), a);
    check("fyl2x", run_fyl2x, b * log2(a), b * log2(a));
    check("f2xm1", run_f2xm1, exp2(a) - 1, b);
    check("fscale", run_fscale, a * 4, b);
    check("fsqrt", run_fsqrt, sqrt(a), b);
    check("frndint", run_frndint, 1, b);
    check("fdiv", run_fdiv, a / b, b);
    check("fadd", run_fadd, a + b, b);
    check("fmul", run_fmul, a * b, b);
    printf("%s: %d failures\n", fails ? "FAILED" : "PASSED", fails);
    return fails;
}
