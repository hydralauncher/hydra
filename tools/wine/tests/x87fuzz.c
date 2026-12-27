/* Runs random x87 programs and prints a checksum of all they store, so that two ways to compute can be compared: with
 * FEX_X87DOUBLES=0 the 80-bit routines do everything. The programs mix precisions and roundings, cross blocks with values on
 * the stack, and check that the other registers and the flags survive.
 * "hard" adds transcendental functions, saved and restored states, MMX, and exceptions whose handler reads and changes the
 * registers, or that comes from a page without access. "threads" does the same on four threads, which another one suspends to read and write their registers.
 * Usage: x87fuzz.exe [first seed] [lines] [programs per line] [plain|hard|threads] [anything, to print what is stored] */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static BOOL hard, print;
static volatile LONG failures;
static __thread ULONG64 state;
static UINT rnd( UINT n ) { state ^= state << 13; state ^= state >> 7; state ^= state << 17; return (UINT)(state >> 20) % n; }

#define OUT 4096
#define FAULT 0xa000  /* a page without access */
#define LOG 0xc000
static __thread BYTE *code, *p, *data;
static __thread int out;
static __thread UINT logged;


static void b( int n, ... ) { va_list a; va_start( a, n ); while (n--) *p++ = va_arg( a, int ); va_end( a ); }
static void d32( UINT v ) { memcpy( p, &v, 4 ); p += 4; }
static void mem( int op, int reg, int at ) { *p++ = op; *p++ = 0x85 | reg << 3; d32( at ); }  /* [rbp + at] */
static int slot( int size ) { int at = OUT + out; out += size; return at; }

/* What a debugger or an exception handler sees of the x87: control word, comparison and top of stack, and the registers */
static LONG CALLBACK handler( EXCEPTION_POINTERS *e )
{
    CONTEXT *c = e->ContextRecord; BYTE *l; DWORD code_ = e->ExceptionRecord->ExceptionCode, old;
#ifdef _WIN64
    XMM_SAVE_AREA32 *f = &c->FltSave; BYTE **pc = (BYTE **)&c->Rip;
#else
    XSAVE_FORMAT *f = (XSAVE_FORMAT *)c->ExtendedRegisters; BYTE **pc = (BYTE **)&c->Eip;
#endif
    BYTE *used[8]; int n = 0;
    if (code_ != EXCEPTION_BREAKPOINT && code_ != EXCEPTION_ACCESS_VIOLATION) return EXCEPTION_CONTINUE_SEARCH;
    for (int i = 0; i < 8; i++) if (f->TagWord >> i & 1) used[n] = (BYTE *)&f->FloatRegisters[n], n++;
    if (logged < 0x3000)
    {
        USHORT words[3] = { f->ControlWord, f->StatusWord & 0x7d00, f->TagWord };
        l = data + LOG + logged; memcpy( l, words, 6 ); l += 6;
        for (int i = 0; i < n; i++, l += 10) memcpy( l, used[i], 10 );
#ifndef _WIN64
        words[0] = c->FloatSave.ControlWord; words[1] = c->FloatSave.StatusWord & 0x7d00; words[2] = c->FloatSave.TagWord;
        memcpy( l, words, 6 ); memcpy( l + 6, c->FloatSave.RegisterArea, n * 10 ); l += 6 + n * 10;
#endif
        logged = l - (data + LOG);
    }
    if (code_ == EXCEPTION_ACCESS_VIOLATION)
    {
        ULONG_PTR at = e->ExceptionRecord->ExceptionInformation[1];
        if (at - (ULONG_PTR)(data + FAULT) >= 4096) return EXCEPTION_CONTINUE_SEARCH;
        VirtualProtect( data + FAULT, 4096, PAGE_READWRITE, &old );
        return EXCEPTION_CONTINUE_EXECUTION;
    }
    if ((*pc)[0] == 0xcc) (*pc)++;
    if (n && (*pc)[2] & 1) used[0][9] ^= 0x80;                      /* the program goes on with another sign */
    if (n > 1 && (*pc)[2] & 2) { BYTE t[10]; memcpy( t, used[0], 10 ); memcpy( used[0], used[1], 10 ); memcpy( used[1], t, 10 ); }
    return EXCEPTION_CONTINUE_EXECUTION;
}

static void fill_inputs(void)
{
    /* 0: 64 floats, 512: 64 doubles, 1024: 64 80-bit floats, 2048: 64 integers of 64 bits, 2560: control words */
    static const USHORT words[] = { 0x007f, 0x027f, 0x037f, 0x0c7f, 0x0e7f, 0x0f7f, 0x047f, 0x067f, 0x087f, 0x0a7f, 0x0b7f, 0x077f };
    for (int i = 0; i < 64; i++)
    {
        UINT f = rnd( 1u << 31 ) ^ rnd( 2 ) << 31; ULONG64 d = (ULONG64)rnd( ~0u ) << 32 | rnd( ~0u ), m = (ULONG64)rnd( ~0u ) << 32 | rnd( ~0u );
        USHORT e;
        switch (rnd( 8 ))
        {
        case 0: break;                                                                  /* anything */
        case 1: f &= 0xff800000; d &= 0xfff0000000000000; m = 0; break;                  /* powers of two, zero, infinity */
        case 2: f = (f & 0x807fffff) | 0x3f800000; d &= 0xffffffffe0000000; break;       /* ties */
        case 3: { float x = (int)rnd( 2000 ) - 1000; double y = x / 2; memcpy( &f, &x, 4 ); memcpy( &d, &y, 8 ); break; }
        default: f = (f & 0x807fffff) | (120 + rnd( 16 )) << 23; d = (d & 0x800fffffffffffff) | (ULONG64)(1015 + rnd( 16 )) << 52;
        }
        /* No signalling NaNs: FEX copies a float that is loaded and stored right away, where a processor makes it quiet */
        if ((f & 0x7f800000) == 0x7f800000 && f & 0x7fffff) f |= 0x400000;
        if ((d >> 52 & 0x7ff) == 0x7ff && d << 12) d |= 1ull << 51;
        memcpy( data + i * 4, &f, 4 ); memcpy( data + 512 + i * 8, &d, 8 );
        e = rnd( 6 ) ? 16383 - 20 + rnd( 40 ) : rnd( 32768 );
        if (e || m >> 63) m |= 1ull << 63;
        if (!rnd( 4 )) m &= ~0x7ffull;
        if (!rnd( 4 )) m &= ~0xffffffffffull;
        e |= rnd( 2 ) << 15; memcpy( data + 1024 + i * 16, &m, 8 ); memcpy( data + 1032 + i * 16, &e, 2 );
        d = (ULONG64)rnd( ~0u ) << 32 | rnd( ~0u ); if (rnd( 2 )) d = (LONG64)d >> rnd( 63 );
        memcpy( data + 2048 + i * 8, &d, 8 );
    }
    for (int i = 0; i < 16; i++) { float x = ((int)rnd( 20001 ) - 10000) / 3000.f; memcpy( data + 2624 + i * 4, &x, 4 ); }
    for (int i = 0; i < 12; i++) memcpy( data + 2560 + i * 2, &words[i], 2 );
}

#define SAVE 0x9000
/* What programs do less often. Returns the change of the depth. */
static int rare( int depth )
{
    static const BYTE one[] = { 0xfe, 0xff, 0xf0 }, two[] = { 0xf5, 0xf8, 0xfd }, pop[] = { 0xf1, 0xf3, 0xf9 };
    switch (rnd( 12 ))
    {
    case 0: case 1: b( 2, 0xd9, one[rnd( 3 )] ); return 0;                                        /* fsin, fcos, f2xm1 */
    case 2: if (depth < 2) return 0; b( 2, 0xd9, two[rnd( 3 )] ); return 0;                       /* fprem1, fprem, fscale */
    case 3: if (depth < 2) return 0; b( 2, 0xd9, pop[rnd( 3 )] ); return -1;                      /* fyl2x, fpatan, fyl2xp1 */
    case 4: if (depth > 5) return 0; mem( 0xd9, 0, 2624 + 4 * rnd( 16 ) ); b( 2, 0xd9, rnd( 2 ) ? 0xf2 : 0xfb ); return 2;  /* fptan, fsincos */
    case 5: if (depth > 6) return 0; b( 2, 0xd9, 0xf4 ); return 1;                                /* fxtract */
    case 6: mem( 0xd9, 6, SAVE ); mem( 0xd9, 5, 2560 + 2 * rnd( 12 ) ); mem( 0xd9, 4, SAVE ); return 0;  /* fnstenv, fldenv */
    case 7: mem( 0xdd, 6, SAVE ); b( 2, 0xd9, 0xe8 ); mem( 0xdd, 4, SAVE ); return 0;             /* fnsave, frstor */
    case 8:                                                                                       /* fxsave, MMX, fxrstor */
        *p++ = 0x0f; mem( 0xae, 0, SAVE ); *p++ = 0x0f; mem( 0x6f, rnd( 8 ), 2048 ); b( 5, 0x0f, 0xfe, 0xc1, 0x0f, 0x77 );
        *p++ = 0x0f; mem( 0xae, 1, SAVE ); return 0;
    case 9: b( 4, 0xcc, 0xeb, 1, rnd( 4 ) ); return 0;                                            /* a breakpoint, and its orders */
    case 10: if (depth > 6) return 0; mem( rnd( 2 ) ? 0xd9 : 0xdd, 0, FAULT + 8 * rnd( 8 ) ); return 1;   /* a load that faults */
    default: mem( rnd( 2 ) ? 0xd9 : 0xdd, 3, FAULT + 64 + 8 * rnd( 8 ) ); return -1;              /* a store that faults */
    }
}

static void program(void)
{
    static const BYTE to_sti[] = { 0xc0, 0xc8, 0xe0, 0xe8, 0xf0, 0xf8 }, from_mem[] = { 0, 1, 4, 5, 6, 7 };
    static const BYTE constants[] = { 0xe8, 0xeb, 0xee, 0xea, 0xed }, unary[] = { 0xe0, 0xe1, 0xfa, 0xfc };
    int depth = 0, k;
    p = code; out = 0;
    b( 4, 0x53, 0x56, 0x57, 0x55 );
#ifdef _WIN64
    b( 3, 0x48, 0x89, 0xcd );
#else
    b( 4, 0x8b, 0x6c, 0x24, 0x14 );
#endif
    b( 4, 0xdb, 0xe3, 0x39, 0xc0 );  /* fninit, cmp eax, eax: known flags */
    for (k = 0; k < 8; k++) if (k != 4 && k != 5) { *p++ = 0xb8 + k; d32( rnd( ~0u ) ); }
#ifdef _WIN64
    for (k = 0; k < 4; k++) { *p++ = 0x41; *p++ = 0xb8 + k; d32( rnd( ~0u ) ); }
#endif
    for (k = 0; k < 6; k++) { *p++ = 0x0f; mem( 0x10, k, 1024 + rnd( 60 ) * 16 ); }
    if (rnd( 2 )) mem( 0xd9, 5, 2560 + 2 * rnd( 12 ) );
    for (int n = 10 + rnd( 60 ); n--;)
    {
        int i = depth ? rnd( depth ) : 0;
        if (depth < 1 || (depth < 7 && !rnd( 4 )))
        {
            switch (rnd( 8 ))
            {
            case 0: case 1: mem( 0xd9, 0, rnd( 64 ) * 4 ); break;
            case 2: case 3: mem( 0xdd, 0, 512 + rnd( 64 ) * 8 ); break;
            case 4: mem( 0xdb, 5, 1024 + rnd( 64 ) * 16 ); break;
            case 5: mem( rnd( 2 ) ? 0xdb : 0xdf, 0, 2048 + rnd( 64 ) * 8 ); break;
            case 6: mem( 0xdf, 5, 2048 + rnd( 64 ) * 8 ); break;
            case 7: b( 2, 0xd9, constants[rnd( 5 )] ); break;
            }
            depth++; continue;
        }
        if (hard && !rnd( 6 )) { depth += rare( depth ); continue; }
        switch (rnd( 20 ))
        {
        case 0: case 1: case 2: b( 2, rnd( 2 ) ? 0xd8 : 0xdc, to_sti[rnd( rnd( 4 ) ? 4 : 6 )] + i ); break;
        case 3: case 4: if (depth > 1) { b( 2, 0xde, to_sti[rnd( rnd( 4 ) ? 4 : 6 )] + 1 + rnd( depth - 1 ) ); depth--; } break;
        case 5: mem( 0xd8, from_mem[rnd( 6 )], rnd( 64 ) * 4 ); break;
        case 6: mem( 0xdc, from_mem[rnd( 6 )], 512 + rnd( 64 ) * 8 ); break;
        case 7: mem( rnd( 2 ) ? 0xda : 0xde, rnd( 2 ), 2048 + rnd( 64 ) * 8 ); break;
        case 8: b( 2, 0xd9, unary[rnd( 4 )] ); break;
        case 9: b( 2, 0xd9, 0xc8 + i ); break;
        case 10: k = rnd( 2 ); mem( 0xd9, 2 + k, slot( 4 ) ); depth -= k; break;
        case 11: k = rnd( 2 ); mem( 0xdd, 2 + k, slot( 8 ) ); depth -= k; break;
        case 12: mem( 0xdb, 7, slot( 16 ) ); depth--; break;
        case 13:  /* the way of old compilers to an integer: truncate, store, back */
            k = rnd( 3 ); mem( 0xd9, 5, 2560 + 2 * (3 + k) );
            if (rnd( 2 )) mem( 0xdb, 3, slot( 4 ) ); else mem( 0xdf, 7, slot( 8 ) );
            mem( 0xd9, 5, 2560 + 2 * k ); depth--; break;
        case 14: k = rnd( 2 ); mem( rnd( 2 ) ? 0xdb : 0xdf, 2 + k, slot( 4 ) ); depth -= k; break;
        case 15: mem( rnd( 2 ) ? 0xdb : 0xdd, 1, slot( 8 ) ); depth--; break;
        case 16: mem( 0xd9, 5, 2560 + 2 * rnd( rnd( 3 ) ? 3 : 12 ) ); break;
        case 17: b( 2, 0xdb, (rnd( 2 ) ? 0xe8 : 0xf0) + i ); *p++ = 0x0f; mem( 0x90 + (rnd( 2 ) ? 2 : rnd( 2 ) ? 10 : 4), 0, slot( 4 ) ); break;
        case 18:  /* only the result of the comparison: exceptions and C1 are not kept */
            k = slot( 4 ); b( 2, 0xd8, 0xd0 + i ); mem( 0xdd, 7, k ); mem( 0x81, 4, k ); d32( 0x4500 ); break;
        case 19: if (rnd( 2 )) b( 2, 0xeb, 0 ); else b( 2, 0xdd, 0xd0 + i ); break;  /* a new block, or fst st(i) */
        }
    }
    *p++ = 0x9c; mem( 0x8f, 0, slot( 8 ) );
    mem( 0x81, 4, OUT + out - 8 ); b( 4, 0xef, 0xff, 0xff, 0xff );      /* AF is not defined after AND */
    for (k = 0; k < 8; k++) if (k != 4 && k != 5) mem( 0x89, k, slot( 4 ) );
#ifdef _WIN64
    for (k = 0; k < 4; k++) { *p++ = 0x44; mem( 0x89, k, slot( 4 ) ); }
#endif
    for (k = 0; k < 6; k++) { *p++ = 0x0f; mem( 0x11, k, slot( 16 ) ); }
    while (depth) { mem( 0xdb, 7, slot( 16 ) ); depth--; }
    b( 7, 0xdb, 0xe3, 0x5d, 0x5f, 0x5e, 0x5b, 0xc3 );
}

static int first = 1, lines = 400, each = 50, workers = 1;
static ULONG64 *sums;

static DWORD WINAPI run( void *arg )
{
    DWORD old;
    data = VirtualAlloc( NULL, 2 * 65536, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE );
    code = VirtualAlloc( NULL, 65536, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE );
    for (int i = (int)(INT_PTR)arg; i < lines; i += workers)
    {
        ULONG64 sum = 14695981039346656037ull;
        state = (first + i) * 0x9e3779b97f4a7c15ull | 1;
        for (int n = 0; n < each; n++)
        {
            fill_inputs(); memset( data + OUT, 0, FAULT - OUT ); logged = 0;
            program(); FlushInstructionCache( GetCurrentProcess(), code, p - code );
            /* twice: some paths are only taken when the first run has changed the control word */
            for (int k = 0; k < 2; k++)
            {
                if (hard) VirtualProtect( data + FAULT, 4096, PAGE_NOACCESS, &old );
                ((void (*)( void * ))code)( data );
            }
            if (hard)
            {
                /* once more without faults, which has to make no difference */
                BYTE *copy = data + 0xf800;
                UINT keep = logged;
                VirtualProtect( data + FAULT, 4096, PAGE_READWRITE, &old );
                memcpy( copy, data + OUT, 1024 ); memcpy( copy + 1024, data + FAULT, 128 );
                logged = 0x3000;
                ((void (*)( void * ))code)( data );
                logged = keep;
                if (memcmp( copy, data + OUT, out < 1024 ? out : 1024 ) || memcmp( copy + 1024, data + FAULT, 128 ))
                {
                    int at = 0; while (at < 1024 && data[OUT + at] == copy[at]) at++; at &= ~3;
                    if (InterlockedIncrement( &failures ) < 5) fprintf( stderr, "%d.%d differs without faults at %x: %08x %08x\n", first + i, n, at, *(int *)(data + OUT + at), *(int *)(copy + at) );
                }
            }
            for (int k = 0; k < out; k++) sum = (sum ^ data[OUT + k]) * 1099511628211ull;
            for (int k = 0; hard && k < 128; k++) sum = (sum ^ data[FAULT + k]) * 1099511628211ull;
            for (UINT k = 0; k < logged; k++) sum = (sum ^ data[LOG + k]) * 1099511628211ull;
            if (print)
            {
                printf( "%d.%d code", first + i, n ); for (BYTE *c = code; c < p; c++) printf( " %02x", *c );
                printf( "\n%d.%d data", first + i, n ); for (int k = 0; k < out; k++) printf( "%s%02x", k & 3 ? "" : " ", data[OUT + k] );
                printf( "\n%d.%d log", first + i, n ); for (UINT k = 0; k < logged; k++) printf( "%s%02x", k & 3 ? "" : " ", data[LOG + k] ); puts( "" );
            }
        }
        sums[i] = sum;
    }
    return 0;
}

int main( int argc, char **argv )
{
    HANDLE threads[4]; DWORD id;
    if (argc > 1) first = atoi( argv[1] );
    if (argc > 2) lines = atoi( argv[2] );
    if (argc > 3) each = atoi( argv[3] );
    if (argc > 4 && strcmp( argv[4], "plain" )) hard = TRUE;
    if (argc > 4 && !strcmp( argv[4], "threads" )) workers = 4;
    print = argc > 5;
    sums = calloc( lines, sizeof(*sums) );
    AddVectoredExceptionHandler( 1, handler );
    for (int i = 0; i < workers; i++) threads[i] = CreateThread( NULL, 0, run, (void *)(INT_PTR)i, 0, &id );
    if (workers == 1) WaitForSingleObject( threads[0], INFINITE );
    else for (UINT n = 0, changed = 0; ; n++)
    {
        CONTEXT c;
        if (WaitForMultipleObjects( workers, threads, TRUE, 0 ) != WAIT_TIMEOUT) { fprintf( stderr, "%u suspended threads changed\n", changed ); break; }
        c.ContextFlags = CONTEXT_FULL | CONTEXT_FLOATING_POINT;
        if (SuspendThread( threads[n & 3] ) == (DWORD)-1) continue;
        if (GetThreadContext( threads[n & 3], &c ) && SetThreadContext( threads[n & 3], &c )) changed++;
        ResumeThread( threads[n & 3] );
        if (!(n & 15)) Sleep( 0 );
    }
    for (int i = 0; i < lines; i++) printf( "%d %016llx\n", first + i, sums[i] );
    if (failures) printf( "%ld programs differ without faults\n", failures );
    return failures != 0;
}
