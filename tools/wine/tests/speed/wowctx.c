/* The 32-bit context around a Unix call: flags, registers, x87, XMM, debug registers, exceptions, another thread.
 *
 * A 32-bit program makes raw Unix calls (opengl32's glGetError, which returns at once without a GL context) with
 * chosen register, flag, x87 and XMM contents and looks at them in the instruction right after the call.
 *
 *   1  128 flag patterns x register, x87 and XMM patterns: everything is as before the call, eax = the status
 *   2  debug registers set on the thread stay as set over 1000 calls
 *   3  a fault inside the Unix call (bad argument pointer). Wine ends such a call with the fault's status and raises
 *      nothing in the program: eax is STATUS_ACCESS_VIOLATION and everything else is as before the call. Should a
 *      Wine raise an exception instead, the handler checks the registers and flags it is shown, changes flags, ebx
 *      and eax, and the code after the call must see the changed values
 *   4  a breakpoint in the instruction right after the call: the handler sees the flags and registers of the call
 *   5  a second thread suspends the caller, and whenever it stopped it inside or right after the call (Eip is the
 *      return address) writes other flags and another ebx: the caller must see each of these, once, right after it
 *   6  an execution breakpoint from a debug register on the instruction after the call (reported, not required)
 *
 * Exit 0 and "0 failed" when all hold. The text printed is the same from run to run but for case 5's count, so the
 * output with a FEX option on and off can also be compared.
 *
 * The index of glGetError in opengl32's Unix function table is Wine's (112 in Wine 12.0-rc3); another one can be
 * given as the first argument. The test stops if a plain call does not return 0.
 *
 * Build: i686-w64-mingw32-clang -O2 -w -o wowctx-i686.exe wowctx.c -lopengl32 -lntdll
 */
#include <windows.h>
#include <winternl.h>
#include <stdio.h>
#include <stdint.h>
#include <string.h>

NTSTATUS WINAPI NtQueryVirtualMemory( HANDLE, const void *, int, void *, SIZE_T, SIZE_T * );

struct regs
{
    uint32_t eflags, eax, ebx, ecx, edx, esi, edi, esp;     /* 0x00 .. 0x1c */
    uint32_t pad[8];
    uint8_t fx[512];                                        /* 0x40 */
} __attribute__((aligned(16)));

struct call
{
    uint32_t handle_lo, handle_hi, code, args;
};

void *unix_dispatcher;
extern char after_call[], after_trap_call[], trap_insn[], after_loop_call[], hw_insn[];
void __cdecl do_call( const struct regs *in, struct regs *out, const struct call *call );
void __cdecl do_call_trap( const struct regs *in, struct regs *out, const struct call *call );
void __cdecl do_call_hw( const struct regs *in, struct regs *out, const struct call *call );
void __cdecl loop_calls( const struct call *call, volatile LONG *stop, uint32_t *log, uint32_t flags );

#define BODY(name, label, extra) \
    ".globl _" #name "\n_" #name ":\n" \
    "pushl %ebp\n movl %esp, %ebp\n pushl %ebx\n pushl %esi\n pushl %edi\n" \
    "movl 8(%ebp), %eax\n fxrstor 0x40(%eax)\n" \
    "movl 16(%ebp), %ecx\n pushl 12(%ecx)\n pushl 8(%ecx)\n pushl 4(%ecx)\n pushl (%ecx)\n" \
    "pushl (%eax)\n" \
    "movl 8(%eax), %ebx\n movl 12(%eax), %ecx\n movl 16(%eax), %edx\n movl 20(%eax), %esi\n movl 24(%eax), %edi\n movl 4(%eax), %eax\n" \
    "popfl\n" \
    "calll *_unix_dispatcher\n" \
    ".globl _" #label "\n_" #label ":\n" \
    extra \
    "pushfl\n cld\n pushl %eax\n movl 12(%ebp), %eax\n popl 4(%eax)\n popl (%eax)\n" \
    "movl %ebx, 8(%eax)\n movl %ecx, 12(%eax)\n movl %edx, 16(%eax)\n movl %esi, 20(%eax)\n movl %edi, 24(%eax)\n movl %esp, 28(%eax)\n" \
    "fxsave 0x40(%eax)\n fninit\n" \
    "leal -12(%ebp), %esp\n popl %edi\n popl %esi\n popl %ebx\n popl %ebp\n ret\n"

__asm__( ".text\n"
         BODY( do_call, after_call, "" )
         BODY( do_call_trap, after_trap_call, ".globl _trap_insn\n_trap_insn:\n int3\n" )
         BODY( do_call_hw, after_hw_call, ".globl _hw_insn\n_hw_insn:\n nop\n" )
         /* loop_calls( call, stop, log, flags ): calls with the given flags and ebx = 0xeb0000eb until *stop; whenever
          * ebx is something else after a call, appends ebx and the flags to the log (log[0] = count) */
         ".globl _loop_calls\n_loop_calls:\n"
         "pushl %ebp\n movl %esp, %ebp\n pushl %ebx\n pushl %esi\n pushl %edi\n"
         "movl 8(%ebp), %esi\n movl 16(%ebp), %edi\n"
         "1:\n movl 12(%ebp), %eax\n cmpl $0, (%eax)\n jne 3f\n"
         "pushl 12(%esi)\n pushl 8(%esi)\n pushl 4(%esi)\n pushl (%esi)\n"
         "movl $0xeb0000eb, %ebx\n pushl 20(%ebp)\n popfl\n"
         "calll *_unix_dispatcher\n"
         ".globl _after_loop_call\n_after_loop_call:\n"
         "pushfl\n cld\n popl %edx\n"
         "cmpl $0xeb0000eb, %ebx\n je 1b\n"
         "movl (%edi), %ecx\n cmpl $4000, %ecx\n jae 1b\n"
         "movl %ebx, 4(%edi,%ecx,8)\n movl %edx, 8(%edi,%ecx,8)\n incl %ecx\n movl %ecx, (%edi)\n jmp 1b\n"
         "3:\n popl %edi\n popl %esi\n popl %ebx\n popl %ebp\n ret\n" );

#define ARITH 0x8d5u    /* CF PF AF ZF SF OF */
#define DF    0x400u
#define SHOWN (ARITH | DF)

static int failed;
static uint32_t seed = 0x1234567;
static uint32_t rnd(void) { seed = seed * 1664525u + 1013904223u; return seed >> 4 ^ seed << 9; }

static void check( int ok, const char *what, uint32_t a, uint32_t b )
{
    if (ok) return;
    if (++failed <= 25) printf( "FAILED: %s (%#x, %#x)\n", what, a, b );
}

static struct regs in, out, seen;
static struct call call;
uint8_t base_fx[512] __attribute__((aligned(16)));

/* an fxsave image with chosen control words, n values on the x87 stack and random XMM registers */
static void make_fx( uint8_t *fx, unsigned k )
{
    static const uint16_t fcw[] = { 0x37f, 0x27f, 0x7f, 0xf7f, 0x67f, 0xb7f };
    static const uint32_t mxcsr[] = { 0x1f80, 0x3f80, 0x5f80, 0x7f80, 0x9f80, 0x1fc0, 0xffc0 };
    unsigned n = k % 9, top = (8 - n) & 7, i, j;
    uint16_t fsw = top << 11;

    memcpy( fx, base_fx, 512 );
    if (k & 1) fsw |= 0x100;    /* C0 */
    if (k & 2) fsw |= 0x200;    /* C1 */
    if (k & 4) fsw |= 0x400;    /* C2 */
    if (k & 8) fsw |= 0x4000;   /* C3 */
    *(uint16_t *)fx = fcw[k % 6];
    *(uint16_t *)(fx + 2) = fsw;
    fx[4] = n ? (uint8_t)(0xff << (8 - n)) : 0;     /* abridged tags: the physical registers 8-n .. 7 */
    *(uint32_t *)(fx + 24) = mxcsr[k % 7];
    for (i = 0; i < 8; i++)
    {
        memset( fx + 32 + i * 16, 0, 16 );
        if (i >= n) continue;
        *(uint32_t *)(fx + 32 + i * 16) = rnd();
        *(uint32_t *)(fx + 36 + i * 16) = rnd() | 0x80000000u;                      /* integer bit: a normal number */
        *(uint16_t *)(fx + 40 + i * 16) = (uint16_t)(0x3f00 + rnd() % 0x200) | (rnd() & 1 ? 0x8000 : 0);
    }
    for (i = 0; i < 8; i++) for (j = 0; j < 4; j++) *(uint32_t *)(fx + 160 + i * 16 + j * 4) = rnd();
}

static int same_fx( const uint8_t *a, const uint8_t *b, const char *what )
{
    unsigned i; int ok = 1;
    if (*(uint16_t *)a != *(uint16_t *)b) { check( 0, "x87 control word", *(uint16_t *)a, *(uint16_t *)b ); ok = 0; }
    if (*(uint16_t *)(a + 2) != *(uint16_t *)(b + 2)) { check( 0, "x87 status word", *(uint16_t *)(a + 2), *(uint16_t *)(b + 2) ); ok = 0; }
    if (a[4] != b[4]) { check( 0, "x87 tags", a[4], b[4] ); ok = 0; }
    /* without the six exception flags: the context of a breakpoint shows the inexact flag set also without this
     * test's option (seen on next9), which is not what is tested here */
    if ((*(uint32_t *)(a + 24) ^ *(uint32_t *)(b + 24)) & ~0x3fu) { check( 0, "MXCSR", *(uint32_t *)(a + 24), *(uint32_t *)(b + 24) ); ok = 0; }
    for (i = 0; i < 8; i++) if (memcmp( a + 32 + i * 16, b + 32 + i * 16, 10 )) { check( 0, "x87 register", i, *(uint32_t *)(b + 32 + i * 16) ); ok = 0; }
    for (i = 0; i < 8; i++) if (memcmp( a + 160 + i * 16, b + 160 + i * 16, 16 )) { check( 0, "XMM register", i, *(uint32_t *)(b + 160 + i * 16) ); ok = 0; }
    (void)what;
    return ok;
}

static void make_in( unsigned k )
{
    uint32_t f = 0x202;
    if (k & 1) f |= 0x001;
    if (k & 2) f |= 0x004;
    if (k & 4) f |= 0x010;
    if (k & 8) f |= 0x040;
    if (k & 16) f |= 0x080;
    if (k & 32) f |= 0x800;
    if (k & 64) f |= DF;
    in.eflags = f;
    in.eax = rnd(); in.ebx = rnd(); in.ecx = rnd(); in.edx = rnd(); in.esi = rnd(); in.edi = rnd();
    make_fx( in.fx, k );
}

/* what an exception handler saw, and what it is to change */
static int mode;                /* 3 fault inside the call, 4 breakpoint after it, 6 debug register */
static int handled;
static CONTEXT handler_ctx;
static DWORD handler_code;
static void *handler_addr;
static DWORD other_code;
static int others;

static LONG CALLBACK handler( EXCEPTION_POINTERS *ptrs )
{
    CONTEXT *ctx = ptrs->ContextRecord;
    DWORD code = ptrs->ExceptionRecord->ExceptionCode;

    if (mode == 3 && code == EXCEPTION_ACCESS_VIOLATION)
    {
        handler_ctx = *ctx; handler_code = code; handler_addr = ptrs->ExceptionRecord->ExceptionAddress; handled++;
        ctx->EFlags ^= ARITH;
        ctx->Ebx = 0xb00b1e5;
        ctx->Eax = 0x12345;
        return EXCEPTION_CONTINUE_EXECUTION;
    }
    if (mode == 4 && (code == EXCEPTION_BREAKPOINT || code == 0x4000001f /* STATUS_WX86_BREAKPOINT */))
    {
        handler_ctx = *ctx; handler_code = code; handler_addr = ptrs->ExceptionRecord->ExceptionAddress; handled++;
        ctx->Eip = (DWORD)(ULONG_PTR)trap_insn + 1;
        return EXCEPTION_CONTINUE_EXECUTION;
    }
    if (mode == 6 && code == EXCEPTION_SINGLE_STEP)
    {
        handler_ctx = *ctx; handler_code = code; handler_addr = ptrs->ExceptionRecord->ExceptionAddress; handled++;
        ctx->Dr7 = 0; ctx->Dr0 = 0;
        return EXCEPTION_CONTINUE_EXECUTION;
    }
    if (mode) { other_code = code; others++; }
    return EXCEPTION_CONTINUE_SEARCH;
}

static void check_ctx_regs( const CONTEXT *ctx, const char *what )
{
    char name[80];
    snprintf( name, sizeof(name), "%s: flags in the handler", what ); check( (ctx->EFlags & SHOWN) == (in.eflags & SHOWN), name, ctx->EFlags, in.eflags );
    snprintf( name, sizeof(name), "%s: ebx in the handler", what ); check( ctx->Ebx == in.ebx, name, ctx->Ebx, in.ebx );
    snprintf( name, sizeof(name), "%s: ecx in the handler", what ); check( ctx->Ecx == in.ecx, name, ctx->Ecx, in.ecx );
    snprintf( name, sizeof(name), "%s: edx in the handler", what ); check( ctx->Edx == in.edx, name, ctx->Edx, in.edx );
    snprintf( name, sizeof(name), "%s: esi in the handler", what ); check( ctx->Esi == in.esi, name, ctx->Esi, in.esi );
    snprintf( name, sizeof(name), "%s: edi in the handler", what ); check( ctx->Edi == in.edi, name, ctx->Edi, in.edi );
    snprintf( name, sizeof(name), "%s: x87 and XMM in the handler", what );
    check( same_fx( in.fx, ctx->ExtendedRegisters, name ), name, 0, 0 );
}

static struct call loop_call;
static volatile LONG loop_stop;
static uint32_t loop_log[1 + 2 * 4000];
#define LOOP_FLAGS 0x203u               /* CF */
#define SET_FLAGS  (0x202u | 0x8c4u)    /* PF ZF SF OF, no CF */

static DWORD WINAPI loop_thread( void *arg )
{
    loop_calls( &loop_call, &loop_stop, loop_log, LOOP_FLAGS );
    return 0;
}

int main( int argc, char **argv )
{
    HMODULE gl = LoadLibraryA( "opengl32.dll" ), ntdll = GetModuleHandleA( "ntdll.dll" );
    void **disp = (void **)GetProcAddress( ntdll, "__wine_unix_call_dispatcher" );
    struct { uint32_t teb; uint32_t ret; } params = { (uint32_t)(ULONG_PTR)NtCurrentTeb(), 0xdeadbeef };
    UINT64 handle = 0;
    unsigned k, checksum = 0, raised = 0;
    CONTEXT ctx;
    NTSTATUS status;

    setvbuf( stdout, NULL, _IONBF, 0 );
    if (!disp || !*disp) { printf( "no Unix call dispatcher: not Wine\n" ); return 2; }
    unix_dispatcher = *disp;
    status = NtQueryVirtualMemory( GetCurrentProcess(), gl, 1000 /* MemoryWineUnixFuncs */, &handle, sizeof(handle), NULL );
    if (status || !handle) { printf( "no Unix library handle for opengl32: %#lx\n", status ); return 2; }
    call.handle_lo = (uint32_t)handle; call.handle_hi = (uint32_t)(handle >> 32);
    call.code = argc > 1 ? atoi( argv[1] ) : 112;
    call.args = (uint32_t)(ULONG_PTR)&params;
    __asm__( "fninit\n fxsave _base_fx\n" );
    AddVectoredExceptionHandler( 1, handler );

    /* 1 */
    make_in( 0 );
    do_call( &in, &out, &call );
    if (out.eax || (params.ret && params.ret != 0x502 /* GL_INVALID_OPERATION: no context */)) { printf( "a plain glGetError call gave status %#x, value %#x: wrong index?\n", out.eax, params.ret ); return 2; }
    for (k = 0; k < 128 * 9; k++)
    {
        make_in( k );
        do_call( &in, &out, &call );
        check( out.eax == 0, "status of the call", out.eax, k );
        check( (out.eflags & SHOWN) == (in.eflags & SHOWN), "flags after the call", out.eflags, in.eflags );
        check( out.ebx == in.ebx && out.esi == in.esi && out.edi == in.edi, "ebx, esi, edi after the call", out.ebx, in.ebx );
        check( out.ecx == in.ecx && out.edx == in.edx, "ecx, edx after the call", out.ecx, in.ecx );
        same_fx( in.fx, out.fx, "after the call" );
        checksum = checksum * 31 + (out.eflags & SHOWN) + out.ebx + out.ecx + out.edx + out.esi + out.edi + *(uint16_t *)(out.fx + 2) + *(uint32_t *)(out.fx + 24);
    }
    printf( "1 flags, registers, x87, XMM over %u calls: checksum %08x, %d failed so far\n", k, checksum, failed );

    /* 2 */
    memset( &ctx, 0, sizeof(ctx) );
    ctx.ContextFlags = CONTEXT_DEBUG_REGISTERS;
    ctx.Dr0 = 0x11110000; ctx.Dr1 = 0x22220000; ctx.Dr2 = 0x33330000; ctx.Dr3 = 0x44440000; ctx.Dr7 = 0;
    check( SetThreadContext( GetCurrentThread(), &ctx ), "setting the debug registers", GetLastError(), 0 );
    for (k = 0; k < 1000; k++) { make_in( k ); do_call( &in, &out, &call ); }
    memset( &ctx, 0, sizeof(ctx) );
    ctx.ContextFlags = CONTEXT_DEBUG_REGISTERS;
    check( GetThreadContext( GetCurrentThread(), &ctx ), "reading the debug registers", GetLastError(), 0 );
    check( ctx.Dr0 == 0x11110000 && ctx.Dr1 == 0x22220000 && ctx.Dr2 == 0x33330000 && ctx.Dr3 == 0x44440000, "debug registers after 1000 calls", ctx.Dr0, ctx.Dr3 );
    ctx.Dr0 = ctx.Dr1 = ctx.Dr2 = ctx.Dr3 = 0;
    SetThreadContext( GetCurrentThread(), &ctx );
    printf( "2 debug registers over 1000 calls: %d failed so far\n", failed );

    /* 3 */
    mode = 3;
    for (k = 0; k < 128; k++)
    {
        struct call bad = call;
        bad.args = 0x10;        /* the Unix side reads the argument block there */
        make_in( k * 7 + 3 );
        handled = 0;
        do_call( &in, &out, &bad );
        if (!handled)
        {
            check( out.eax == 0xc0000005, "status of the call that faulted", out.eax, k );
            check( (out.eflags & SHOWN) == (in.eflags & SHOWN), "flags after the call that faulted", out.eflags, in.eflags );
            check( out.ebx == in.ebx && out.esi == in.esi && out.edi == in.edi && out.ecx == in.ecx && out.edx == in.edx, "registers after the call that faulted", out.ebx, in.ebx );
            same_fx( in.fx, out.fx, "after the call that faulted" );
            continue;
        }
        raised++;
        check( handled == 1, "one access violation inside the call", handled, k );
        check( handler_ctx.Eip == (DWORD)(ULONG_PTR)after_call, "Eip in the handler is the return address", handler_ctx.Eip, (DWORD)(ULONG_PTR)after_call );
        check_ctx_regs( &handler_ctx, "fault inside the call" );
        check( (out.eflags & SHOWN) == ((in.eflags ^ ARITH) & SHOWN), "flags changed by the handler", out.eflags, in.eflags ^ ARITH );
        check( out.ebx == 0xb00b1e5 && out.eax == 0x12345, "ebx and eax changed by the handler", out.ebx, out.eax );
        check( out.esi == in.esi && out.edi == in.edi && out.ecx == in.ecx && out.edx == in.edx, "other registers after the handler", out.esi, in.esi );
        same_fx( in.fx, out.fx, "after the handler" );
    }
    printf( "3 fault inside the call, %u times (%u raised an exception, the others returned its status): %d failed so far\n", k, raised, failed );

    /* 4 */
    mode = 4;
    for (k = 0; k < 128; k++)
    {
        make_in( k * 5 + 1 );
        handled = 0;
        do_call_trap( &in, &out, &call );
        check( handled == 1, "one breakpoint after the call", handled, other_code );
        if (handled != 1) continue;
        check( handler_ctx.Eax == 0, "eax in the handler is the status", handler_ctx.Eax, 0 );
        check_ctx_regs( &handler_ctx, "breakpoint after the call" );
        check( (out.eflags & SHOWN) == (in.eflags & SHOWN), "flags after the breakpoint", out.eflags, in.eflags );
        check( out.ebx == in.ebx && out.esi == in.esi && out.edi == in.edi, "registers after the breakpoint", out.ebx, in.ebx );
        same_fx( in.fx, out.fx, "after the breakpoint" );
    }
    printf( "4 breakpoint right after the call, %u times: %d failed so far\n", k, failed );
    mode = 0;

    /* 5 */
    {
        HANDLE thread;
        unsigned sets = 0, tries = 0, i;
        loop_call = call;
        thread = CreateThread( NULL, 0, loop_thread, NULL, 0, NULL );
        Sleep( 50 );
        while (sets < 300 && tries < 200000)
        {
            tries++;
            if (SuspendThread( thread ) == (DWORD)-1) break;
            memset( &ctx, 0, sizeof(ctx) );
            ctx.ContextFlags = CONTEXT_CONTROL | CONTEXT_INTEGER;
            if (GetThreadContext( thread, &ctx ) && ctx.Eip == (DWORD)(ULONG_PTR)after_loop_call && ctx.Ebx == 0xeb0000eb)
            {
                check( (ctx.EFlags & SHOWN) == (LOOP_FLAGS & SHOWN), "flags of the stopped thread", ctx.EFlags, LOOP_FLAGS );
                ctx.EFlags = (ctx.EFlags & ~SHOWN) | (SET_FLAGS & SHOWN);
                ctx.Ebx = 0x5e700000 + sets;
                if (SetThreadContext( thread, &ctx )) sets++;
            }
            ResumeThread( thread );
            if (!(tries & 7)) Sleep( 0 );
        }
        InterlockedExchange( &loop_stop, 1 );
        WaitForSingleObject( thread, 10000 );
        check( sets > 0, "the thread was never stopped at the call", tries, 0 );
        check( loop_log[0] == sets, "every change seen once", loop_log[0], sets );
        for (i = 0; i < loop_log[0] && i < 4000; i++)
        {
            check( loop_log[1 + 2 * i] == 0x5e700000 + i, "ebx written by the other thread, in order", loop_log[1 + 2 * i], i );
            check( (loop_log[2 + 2 * i] & SHOWN) == (SET_FLAGS & SHOWN), "flags written by the other thread", loop_log[2 + 2 * i], SET_FLAGS );
        }
        printf( "5 flags and ebx written by another thread at the call: %s (see stderr for the count), %d failed so far\n", sets ? "seen" : "never stopped there", failed );
        fprintf( stderr, "case 5: %u changes in %u tries\n", sets, tries );
    }

    /* 6 */
    mode = 6;
    memset( &ctx, 0, sizeof(ctx) );
    ctx.ContextFlags = CONTEXT_DEBUG_REGISTERS;
    ctx.Dr0 = (DWORD)(ULONG_PTR)hw_insn; ctx.Dr7 = 1;      /* execution breakpoint 0, local */
    SetThreadContext( GetCurrentThread(), &ctx );
    make_in( 77 );
    handled = 0;
    do_call_hw( &in, &out, &call );
    if (handled)
    {
        check( handler_addr == (void *)hw_insn, "address of the debug register breakpoint", (uint32_t)(ULONG_PTR)handler_addr, (uint32_t)(ULONG_PTR)hw_insn );
        check_ctx_regs( &handler_ctx, "debug register breakpoint" );
    }
    check( (out.eflags & SHOWN) == (in.eflags & SHOWN) && out.ebx == in.ebx, "flags and ebx after the debug register breakpoint", out.eflags, in.eflags );
    memset( &ctx, 0, sizeof(ctx) );
    ctx.ContextFlags = CONTEXT_DEBUG_REGISTERS;
    SetThreadContext( GetCurrentThread(), &ctx );
    printf( "6 execution breakpoint from a debug register after the call: %s, %d failed so far\n", handled ? "raised" : "not raised", failed );

    printf( "%d failed\n", failed );
    return failed != 0;
}
