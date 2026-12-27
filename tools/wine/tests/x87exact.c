/* The x87 with FEX_X87DOUBLES=1 and 0 must give the same bits. Prints a hash of all results for each
 * operation, precision, rounding and MXCSR; the caller compares the output of the two runs.
 * x87exact <operation> <control word in hex> <mxcsr in hex> prints every result instead. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef unsigned long long u64;
typedef struct { u64 low; unsigned short high; unsigned short pad[3]; } f80;

#ifdef _WIN64
#define AX "rax"
#else
#define AX "eax"
#endif
#define STACK "st", "st(1)", "st(2)", "st(3)", "st(4)", "st(5)", "st(6)", "st(7)", "memory", "cc"
#define RUN(code) __asm__ volatile( code : : [a] "r" (a), [b] "r" (b), [o] "r" (o), [t] "r" (t) : STACK, "eax", "xmm0" )
#define OP(name, code) static void name( const f80 *a, const f80 *b, unsigned char (*o)[512], unsigned char (*t)[512] ) { RUN( code ); }

/* a in st(1), b in st. Everything ends with an empty stack. The status word goes to o[500]. */
#define LOAD "fnclex; fldt (%[a]); fldt (%[b]); "
#define STATUS "fnstsw %%ax; movw %%ax, 500(%[o]); "
#define ONE  STATUS "fstpt (%[o]); fstp %%st(0)"
#define TWO  STATUS "fstpt (%[o]); fstpt 16(%[o])"
/* the value also survives a jump, for which the registers go to memory */
#define JUMP "jmp 1f; .byte 0x0f, 0x0b; 1: "

OP( add, LOAD "fadd %%st(1), %%st; " ONE )
OP( sub, LOAD "fsub %%st(1), %%st; " JUMP ONE )
OP( subr, LOAD "fsubr %%st(1), %%st; " ONE )
OP( mul, LOAD "fmul %%st(1), %%st; " JUMP ONE )
OP( divide, LOAD "fdiv %%st(1), %%st; " ONE )
OP( divr, LOAD "fdivr %%st(1), %%st; " ONE )
OP( root, LOAD "fsqrt; " ONE )
OP( round_int, LOAD "frndint; " ONE )
OP( change, LOAD "fchs; fxch; fabs; " JUMP TWO )
OP( store80, LOAD JUMP TWO )
OP( store64, LOAD "fstl 32(%[o]); fstpl 40(%[o]); fstpl 48(%[o]); " STATUS )
OP( store32, LOAD "fsts 32(%[o]); fstps 40(%[o]); fstps 48(%[o]); " STATUS )
OP( int16, LOAD "fists 32(%[o]); fistps 40(%[o]); fistps 48(%[o]); " STATUS )
OP( int32, LOAD "fistl 32(%[o]); fistpl 40(%[o]); fistpl 48(%[o]); " STATUS )
OP( int64, LOAD "fistpll 32(%[o]); fistpll 40(%[o]); " STATUS )
OP( trunc16, LOAD "fisttps 32(%[o]); fisttps 40(%[o]); " STATUS )
OP( trunc32, LOAD "fisttpl 32(%[o]); fisttpl 40(%[o]); " STATUS )
OP( trunc64, LOAD "fisttpll 32(%[o]); fisttpll 40(%[o]); " STATUS )
OP( bcd, LOAD "fbstp 32(%[o]); fbstp 48(%[o]); " STATUS "fnclex; fbld 32(%[o]); fstpt (%[o])" )
/* the bytes of the operands as other types */
OP( load32, "fnclex; flds (%[a]); flds (%[b]); " TWO )
OP( load64, "fnclex; fldl (%[a]); fldl (%[b]); " TWO )
OP( fild16, "fnclex; filds (%[a]); filds (%[b]); " TWO )
OP( fild32, "fnclex; fildl (%[a]); fildl (%[b]); " TWO )
OP( fild64, "fnclex; fildll (%[a]); fildll (%[b]); " TWO )
OP( copy64, "fnclex; fildll (%[a]); fistpll 32(%[o]); fildll (%[b]); " JUMP "fistpll 40(%[o]); " STATUS )
OP( copyf, "fnclex; flds (%[a]); fstps 32(%[o]); fldl (%[b]); fstpl 40(%[o]); " STATUS )
OP( mem32, LOAD "fadds (%[a]); fsubs (%[b]); fmuls (%[a]); fdivs (%[b]); fsubrs (%[a]); fdivrs (%[b]); " TWO )
OP( mem64, LOAD "faddl (%[a]); fsubl (%[b]); fmull (%[a]); fdivl (%[b]); fsubrl (%[a]); fdivrl (%[b]); " TWO )
OP( memint, LOAD "fiadds (%[a]); fisubl (%[b]); fimull (%[a]); fidivs (%[b]); fisubrs (%[a]); fidivrl (%[b]); " TWO )
OP( pops, LOAD "fld %%st(1); faddp %%st, %%st(1); fld %%st(1); fmulp %%st, %%st(1); fld %%st(1); fsubp %%st, %%st(1); "
          "fld %%st(1); fdivp %%st, %%st(1); " TWO )
/* only FCOMI and the like change the flags of the CPU */
#define FLAGS(to) "mov $0x7fffffff, %%eax; add $1, %%eax; fcom %%st(1); ftst; fcoms (%[a]); pushf; pop %%" AX "; and $0x8d5, %%eax; mov %%eax, " to "(%[o]); "
OP( compare, LOAD FLAGS("52") "fucom %%st(1); fnstsw 32(%[o]); fcom %%st(1); fnstsw 34(%[o]); ftst; fnstsw 36(%[o]); fxam; fnstsw 38(%[o]); "
             "fcoms (%[a]); fnstsw 40(%[o]); fcoml (%[a]); fnstsw 42(%[o]); ficoms (%[a]); fnstsw 44(%[o]); ficoml (%[a]); fnstsw 46(%[o]); "
             "fucompp; fnstsw 48(%[o])" )
OP( comparei, LOAD "fucomi %%st(1), %%st; pushf; pop %%" AX "; and $0x45, %%eax; mov %%eax, 32(%[o]); "
              "xor %%eax, %%eax; add $1, %%eax; fcomi %%st(1), %%st; pushf; pop %%" AX "; and $0x45, %%eax; mov %%eax, 36(%[o]); "
              "fucomi %%st(1), %%st; fcmovb %%st(1), %%st; fcmovnbe %%st(1), %%st; fcmovu %%st(1), %%st; fcmove %%st(1), %%st; " TWO )
OP( xtract, LOAD "fxtract; fstpt 32(%[o]); " TWO )
OP( remainder_, LOAD "fprem; fnstsw 32(%[o]); fstpt 48(%[o]); fldt (%[b]); fprem1; fnstsw 34(%[o]); " TWO )
OP( scale, LOAD "fscale; " ONE )
OP( trig, LOAD "fsin; fstpt 32(%[o]); fcos; fstpt 48(%[o]); fldt (%[a]); fsincos; fstpt 64(%[o]); fstpt 80(%[o]); "
          "fldt (%[b]); fptan; fstpt 96(%[o]); fstpt 112(%[o]); " STATUS )
OP( logs, LOAD "fpatan; fstpt 32(%[o]); " LOAD "fyl2x; fstpt 48(%[o]); " LOAD "fyl2xp1; fstpt 64(%[o]); fldt (%[a]); f2xm1; fstpt 80(%[o]); " STATUS )
OP( constants, "fnclex; fld1; fldz; fldpi; fldl2e; fldl2t; fldlg2; fldln2; fstpt (%[o]); fstpt 16(%[o]); fstpt 32(%[o]); "
               "fstpt 48(%[o]); fstpt 64(%[o]); fstpt 80(%[o]); fstpt 96(%[o]); " STATUS )
/* all eight registers in every way to save them */
#define FILL LOAD "fld %%st(1); fadd %%st(1), %%st; fld1; fldl (%[a]); fildl (%[b]); fldpi; fchs; fldz; "
OP( save, FILL "fnsave (%[t]); fldcw (%[t]); frstor (%[t]); fstpt 128(%[o]); fstpt 144(%[o]); fstpt 160(%[o]); fstpt 176(%[o]); fstpt 192(%[o]); "
          "fstpt 208(%[o]); fstpt 224(%[o]); fstpt 240(%[o]); "
          "movups 28(%[t]), %%xmm0; movups %%xmm0, (%[o]); movups 44(%[t]), %%xmm0; movups %%xmm0, 16(%[o]); movups 60(%[t]), %%xmm0; "
          "movups %%xmm0, 32(%[o]); movups 76(%[t]), %%xmm0; movups %%xmm0, 48(%[o]); movups 92(%[t]), %%xmm0; movups %%xmm0, 64(%[o])" )
OP( fxsave_, FILL "fxsave (%[t]); fxrstor (%[t]); fmul %%st(1), %%st; fstpt (%[o]); fstpt 16(%[o]); fstpt 32(%[o]); fstpt 48(%[o]); "
             "fstpt 64(%[o]); fstpt 80(%[o]); fstpt 96(%[o]); fstpt 112(%[o]); "
             "movups 32(%[t]), %%xmm0; movups %%xmm0, 128(%[o]); movups 48(%[t]), %%xmm0; movups %%xmm0, 144(%[o]); movups 64(%[t]), %%xmm0; "
             "movups %%xmm0, 160(%[o]); movups 80(%[t]), %%xmm0; movups %%xmm0, 176(%[o]); movups 96(%[t]), %%xmm0; movups %%xmm0, 192(%[o]); "
             "movups 112(%[t]), %%xmm0; movups %%xmm0, 208(%[o]); movups 128(%[t]), %%xmm0; movups %%xmm0, 224(%[o]); movups 144(%[t]), %%xmm0; "
             "movups %%xmm0, 240(%[o])" )
/* the MMX registers are the significands, not the top of the stack */
OP( mmx, FILL "movq %%mm0, (%[o]); movq %%mm1, 8(%[o]); movq %%mm2, 16(%[o]); movq %%mm3, 24(%[o]); movq %%mm4, 32(%[o]); "
         "movq %%mm5, 40(%[o]); movq %%mm6, 48(%[o]); paddb %%mm6, %%mm7; movq %%mm7, 56(%[o]); "
         "fstpt 64(%[o]); fstpt 80(%[o]); fstpt 96(%[o]); fstpt 112(%[o]); fninit; fldcw 508(%[t])" )
/* the settings change in the middle, as compilers did to truncate */
OP( settings, LOAD "fadd %%st(1), %%st; fstl 16(%[o]); fnstcw 32(%[o]); movw 32(%[o]), %%ax; orw $0xc00, %%ax; movw %%ax, 34(%[o]); "
              "fldcw 34(%[o]); fistl 40(%[o]); fld %%st(0); fistpll 48(%[o]); fmul %%st(1), %%st; fstl 56(%[o]); andw $0xfcff, %%ax; "
              "movw %%ax, 36(%[o]); fldcw 36(%[o]); fadd %%st(1), %%st; fsts 64(%[o]); fldcw 32(%[o]); fmul %%st(1), %%st; " ONE )
/* longer sums whose parts stay on the stack */
OP( chain, LOAD "fld %%st(1); fmul %%st(0), %%st; fld %%st(1); fmul %%st(0), %%st; faddp; fsqrt; fstl 32(%[o]); fdivrp; "
           "mov $5, %%eax; 2: fld %%st(0); fmul %%st(2), %%st; fadds (%[b]); fxch; fsubl (%[a]); faddp; dec %%eax; jnz 2b; " TWO )

/* another thread reads and writes the registers */
static HANDLE other;
static struct { const f80 *a, *b; unsigned char (*o)[512], (*t)[512]; } job;
static HANDLE job_start, job_done;
static unsigned int control, mxcsr;

static void set_modes(void)
{
    unsigned short fcw = control;
    __asm__ volatile( "fninit; fldcw %0; ldmxcsr %1" : : "m" (fcw), "m" (mxcsr) );
}

static DWORD WINAPI context_thread( void *arg )
{
    for (;;)
    {
        const f80 *a, *b; unsigned char (*o)[512], (*t)[512];
        WaitForSingleObject( job_start, INFINITE );
        a = job.a; b = job.b; o = job.o; t = job.t;
        set_modes();
        RUN( FILL "movl $1, (%[t]); 1: pause; cmpl $1, (%[t]); je 1b; fstpt (%[o]); fstpt 16(%[o]); fstpt 32(%[o]); fstpt 48(%[o]); "
             "fstpt 64(%[o]); fstpt 80(%[o]); fstpt 96(%[o]); fstpt 112(%[o])" );
        SetEvent( job_done );
    }
}

static void context( const f80 *a, const f80 *b, unsigned char (*o)[512], unsigned char (*t)[512] )
{
    CONTEXT ctx = { 0 };

    if (!other)
    {
        job_start = CreateEventA( NULL, FALSE, FALSE, NULL ); job_done = CreateEventA( NULL, FALSE, FALSE, NULL );
        other = CreateThread( NULL, 0, context_thread, NULL, 0, NULL );
    }
    job.a = a; job.b = b; job.o = o; job.t = t;
    *(volatile LONG *)*t = 0;
    SetEvent( job_start );
    while (!*(volatile LONG *)*t) YieldProcessor();
    SuspendThread( other );
#ifdef _WIN64
    ctx.ContextFlags = CONTEXT_FLOATING_POINT;
    GetThreadContext( other, &ctx );
    for (int i = 0; i < 8; i++) memcpy( *o + 256 + i * 10, &ctx.FltSave.FloatRegisters[i], 10 );
#else
    ctx.ContextFlags = CONTEXT_FLOATING_POINT;
    GetThreadContext( other, &ctx );
    memcpy( *o + 256, ctx.FloatSave.RegisterArea, 80 );
#endif
    SetThreadContext( other, &ctx );
    ResumeThread( other );
    *(volatile LONG *)*t = 2;
    WaitForSingleObject( job_done, INFINITE );
}

static const struct { const char *name; void (*run)( const f80 *, const f80 *, unsigned char (*)[512], unsigned char (*)[512] ); int count; } ops[] =
{
#define ENTRY(x) { #x, x, 1500 }
    ENTRY(add), ENTRY(sub), ENTRY(subr), ENTRY(mul), ENTRY(divide), ENTRY(divr), ENTRY(root), ENTRY(round_int), ENTRY(change),
    ENTRY(store80), ENTRY(store64), ENTRY(store32), ENTRY(int16), ENTRY(int32), ENTRY(int64), ENTRY(trunc16), ENTRY(trunc32),
    ENTRY(trunc64), ENTRY(bcd), ENTRY(load32), ENTRY(load64), ENTRY(fild16), ENTRY(fild32), ENTRY(fild64), ENTRY(copy64), ENTRY(copyf),
    ENTRY(mem32), ENTRY(mem64), ENTRY(memint), ENTRY(pops), ENTRY(compare), ENTRY(comparei), ENTRY(xtract), ENTRY(remainder_),
    ENTRY(scale), { "trig", trig, 100 }, { "logs", logs, 100 }, { "constants", constants, 2 }, ENTRY(save), ENTRY(fxsave_), ENTRY(mmx),
    ENTRY(settings), ENTRY(chain), { "context", context, 60 },
};

static u64 seed;
static u64 rnd(void) { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; return seed; }

static f80 from_double( u64 bits )
{
    f80 f = { 0 };
    unsigned int exp = bits >> 52 & 0x7ff;
    f.low = exp ? 1ull << 63 | bits << 11 : 0;
    f.high = (exp ? exp + 0x3c00 : 0) | (bits >> 63) << 15;
    return f;
}

static const f80 special[] =
{
    { 0, 0 }, { 0, 0x8000 }, { 1ull << 63, 0x3fff }, { 1ull << 63, 0xbfff }, { 1ull << 63, 0x7fff }, { 1ull << 63, 0xffff },
    { 0xc000000000000000, 0x7fff }, { 0xc000000000000000, 0xffff }, { 0x8000000000000001, 0x7fff }, { 0xffffffffffffffff, 0xffff },
    { 1, 0 }, { 0x7fffffffffffffff, 0 }, { 1ull << 63, 0 }, { 1ull << 63, 1 }, { ~0ull, 0x7ffe },      /* the ends of the range */
    { 1, 0x3fff }, { 0x4000000000000000, 0x4000 }, { 0, 0x7fff }, { 0, 0x4001 },                       /* no longer valid */
    { 1ull << 63, 0x3c01 }, { 1ull << 63, 0x3c00 }, { 1ull << 63, 0x3bcd }, { 1ull << 63, 0x3bcc },    /* the smallest doubles */
    { 0xfffffffffffff800, 0x3c00 }, { 0xfffffffffffff800, 0x43fe }, { 0xfffffffffffffc00, 0x43fe }, { 1ull << 63, 0x43ff }, /* the largest */
    { 0xffffff0000000000, 0x407e }, { 0xffffff8000000000, 0x407e }, { 1ull << 63, 0x3f81 }, { 1ull << 63, 0x3f6a }, { 1ull << 63, 0x3f69 },
    { 0xfffffffffffff800, 0x3ffe }, { 0xfffffffffffff800, 0x3fff }, { 0x8000000000000800, 0x3fff }, { 0x8000000000000400, 0x3fff },
    { 0x8000008000000000, 0x3fff }, { 0x8000010000000000, 0x3fff }, { 0x8000018000000000, 0x3fff }, { 1ull << 63, 0x3ffe },
    { 0xc000000000000000, 0x3fff }, { 1ull << 63, 0x400e }, { 0xfffe000000000000, 0x400d }, { 0xffff000000000000, 0x400d },
    { 1ull << 63, 0x401e }, { 1ull << 63, 0xc01e }, { 0xfffffffe00000000, 0x401d }, { 0xffffffff00000000, 0x401d },
    { 1ull << 63, 0x403e }, { 1ull << 63, 0xc03e }, { 0xfffffffffffff800, 0x403d }, { ~0ull, 0x403e }, { 1ull << 63, 0xc00e },
    { 1ull << 63, 0x3fc9 }, { 1ull << 63, 0x3fca }, { 1ull << 63, 0x3fe6 }, { 1ull << 63, 0x3fe7 },    /* half a unit of 1 */
};
#define SPECIAL (sizeof(special) / sizeof(special[0]))

static f80 value(void)
{
    f80 f = { 0 };
    u64 r = rnd();
    float s;
    double d;

    switch (r % 10)
    {
    case 0: return special[(r >> 8) % SPECIAL];
    case 1: f.low = rnd() | 1ull << 63; f.high = 0x3fff - 70 + (r >> 8) % 140 | (r >> 63) << 15; return f;       /* all bits */
    case 2: f.low = rnd(); f.high = rnd(); return f;                                                       /* anything */
    case 3: d = (int)(r >> 40) - (1 << 23); break;
    case 4: s = ((int)(r >> 34) - (1 << 29)) / 65536.0f; d = s; break;
    case 5: return from_double( rnd() & 0x800fffffe0000000 | (u64)(1023 - 160 + (r >> 8) % 320) << 52 );  /* floats and beyond */
    case 6: return from_double( rnd() & 0x800fffffffffffff | (u64)(1 + (r >> 8) % 2046) << 52 );          /* any exponent */
    case 7: return from_double( rnd() & 0x800ffffff0000000 | (u64)(1023 - 30 + (r >> 8) % 60) << 52 );    /* many midpoints of floats */
    default: return from_double( rnd() & 0x800fffffffffffff | (u64)(1023 - 40 + (r >> 8) % 80) << 52 );
    }
    memcpy( &r, &d, 8 );
    return from_double( r );
}

static f80 from_value( double d ) { u64 bits; memcpy( &bits, &d, 8 ); return from_double( bits ); }

/* operands whose result is at, or right next to, the middle of two floats */
static void near_tie( int kind, f80 *a, f80 *b )
{
    static const double tiny[] = { 0, 0x1p-54, -0x1p-54, 0x1p-60, -0x1p-60, 0x1p-90, -0x1p-90, 0x1p-53, -0x1p-53 };
    u64 r = rnd(), mid = r & 0x800fffffe0000000 | 0x10000000 | (u64)(1023 - 20 + (r & 31)) << 52;
    volatile double m, x, y;
    double other;

    memcpy( &other, &mid, 8 ); m = other;
    mid = rnd() & 0x800fffffffffffff | (u64)(1023 - 8 + (r >> 5 & 15)) << 52;
    memcpy( &other, &mid, 8 );
    switch (kind)
    {
    case 0: x = m * tiny[(r >> 9) % 9]; y = m; break;       /* y + x */
    case 1: x = other; y = m - x; break;                    /* y + x, both large */
    case 2: x = other; y = m / x; break;                    /* y * x */
    case 3: x = other; y = m * x; break;                    /* y / x */
    default: x = other; y = m * m; break;                   /* root of y */
    }
    *a = from_value( x ); *b = from_value( y );
}

static u64 run_op( int i, BOOL print )
{
    static unsigned char o[512] __attribute__((aligned(16))), t[512] __attribute__((aligned(16)));
    static f80 a, b;
    u64 hash = 14695981039346656037ull;
    unsigned int normal = 0x1f80;
    int k, n, count = ops[i].count, all = count == 1500 ? SPECIAL * SPECIAL : 0;

    seed = 0x9e3779b97f4a7c15ull + i;
    for (n = 0; n < count + all; n++)
    {
        if (n < all) { a = special[n / SPECIAL]; b = special[n % SPECIAL]; }
        else { a = value(); b = value(); }
        if (n >= all && n % 3 == 0)
        {
            if (ops[i].run == add || ops[i].run == sub || ops[i].run == subr) near_tie( rnd() >> 20 & 1, &a, &b );
            else if (ops[i].run == mul) near_tie( 2, &a, &b );
            else if (ops[i].run == divide) near_tie( 3, &a, &b );
            else if (ops[i].run == divr) near_tie( 3, &b, &a );
            else if (ops[i].run == root) near_tie( 4, &a, &b );
            if (ops[i].run == sub && n & 1) a.high ^= 0x8000;
        }
        /* as the operands of instructions that read other types */
        if (n >= all && (n & 1) && (ops[i].run == mem32 || ops[i].run == load32 || ops[i].run == copyf))
        { a.low = rnd() & 0x87ffffff87ffffff | 0x3800000038000000; b.low = rnd() & 0x87ffffff87ffffff | 0x3800000038000000; }
        if (n >= all && (n & 1) && (ops[i].run == mem64 || ops[i].run == load64 || ops[i].run == chain))
        { a.low = rnd() & 0x807fffffffffffff | 0x3f80000000000000; b.low = rnd() & 0x807fffffffffffff | 0x3f80000000000000; }
        memset( o, 0, sizeof(o) ); memset( t, 0, sizeof(t) );
        *(unsigned short *)(t + 508) = control;
        set_modes();
        ops[i].run( &a, &b, &o, &t );
        __asm__ volatile( "fninit; ldmxcsr %0" : : "m" (normal) );
        if (print)
        {
            printf( "%04x:%016llx %04x:%016llx ->", a.high, a.low, b.high, b.low );
            for (k = 0; k < 512; k++) { if (!(k % 16)) printf( " " ); printf( "%02x", o[k] ); }
            printf( "\n" );
        }
        for (k = 0; k < 512; k += 8) { hash ^= *(u64 *)(o + k); hash *= 1099511628211ull; hash ^= hash >> 32; }
    }
    return hash;
}

int main( int argc, char **argv )
{
    static const unsigned int modes[] = { 0x1f80, 0x9fc0, 0x3f80, 0x7f80 };  /* plain, no denormals, down, toward zero */
    unsigned int i, m, c;

    for (i = 0; i < sizeof(ops) / sizeof(ops[0]); i++)
    {
        if (argc > 3)
        {
            if (strcmp( argv[1], ops[i].name )) continue;
            control = strtoul( argv[2], NULL, 16 ); mxcsr = strtoul( argv[3], NULL, 16 );
            run_op( i, TRUE );
            continue;
        }
        for (m = 0; m < 4; m++) for (c = 0; c < 16; c++)  /* precision in the low bits, 1 is reserved */
        {
            if (m && (c & 3) == 1) continue;
            control = 0x7f | c << 8; mxcsr = modes[m];
            printf( "%s %x %x %016llx\n", ops[i].name, control, mxcsr, run_op( i, FALSE ));
        }
    }
    return 0;
}
