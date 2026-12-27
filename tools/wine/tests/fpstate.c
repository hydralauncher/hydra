/* The floating point state of a thread (x87 control word and stack, MXCSR) has to survive everything that interrupts it.
 * Veloren's sound decoder failed because a thread went on with control word 0 after an exception: single precision, and
 * 625 to the power of 1/4 was 4.9999995. */
#include <windows.h>
#include <stdio.h>

struct state { WORD cw; DWORD mxcsr; double st0; };
static int failed; static volatile LONG spin, seen, in_handler; static WORD handler_cw; static DWORD handler_mxcsr; static int change;

static LONG CALLBACK handler( EXCEPTION_POINTERS *e )
{
    CONTEXT *c = e->ContextRecord; DWORD code = e->ExceptionRecord->ExceptionCode;
    in_handler++;
#ifdef _WIN64
    handler_cw = c->FltSave.ControlWord; handler_mxcsr = c->MxCsr;
    if (change) c->FltSave.ControlWord = 0x0c7f, c->MxCsr = c->FltSave.MxCsr = 0x7f80;
#else
    handler_cw = *(WORD *)c->ExtendedRegisters; handler_mxcsr = *(DWORD *)(c->ExtendedRegisters + 24);
    if (change) c->FloatSave.ControlWord = *(WORD *)c->ExtendedRegisters = 0x0c7f, *(DWORD *)(c->ExtendedRegisters + 24) = 0x7f80;
#endif
#ifdef _WIN64
#define PC c->Rip
#else
#define PC c->Eip
#endif
    if (code == EXCEPTION_ILLEGAL_INSTRUCTION || code == EXCEPTION_ACCESS_VIOLATION) PC += 2;
    else if (code == EXCEPTION_BREAKPOINT) PC += 1;
    else if (code != 0xe0001234) return EXCEPTION_CONTINUE_SEARCH;
    return EXCEPTION_CONTINUE_EXECUTION;
}

static void CALLBACK apc( ULONG_PTR arg ) { seen++; }
static void do_raise( void ) { RaiseException( 0xe0001234, 0, 0, NULL ); }
static void do_illegal( void ) { __asm__ volatile( "ud2" ); }
static void do_breakpoint( void ) { __asm__ volatile( "int3" ); }
static void do_access( void ) { __asm__ volatile( "movl (%0),%%eax" :: "c"((void *)0) : "eax" ); }
static void do_apc( void ) { QueueUserAPC( apc, GetCurrentThread(), 0 ); SleepEx( 0, TRUE ); }
static void do_syscall( void ) { Sleep( 1 ); VirtualFree( VirtualAlloc( NULL, 4096, MEM_COMMIT, PAGE_READWRITE ), 0, MEM_RELEASE ); }
static DWORD WINAPI suspender( void *thread )
{
    CONTEXT c;
    for (int i = 0; i < 20; i++)
    {
        memset( &c, 0, sizeof(c) ); c.ContextFlags = CONTEXT_FULL | CONTEXT_FLOATING_POINT;
#ifndef _WIN64
        c.ContextFlags |= CONTEXT_EXTENDED_REGISTERS;
#endif
        SuspendThread( thread );
        if (GetThreadContext( thread, &c )) SetThreadContext( thread, &c );
        ResumeThread( thread ); Sleep( 1 );
    }
    spin = 0; return 0;
}
static void do_suspend( void )
{
    HANDLE self, t; DuplicateHandle( GetCurrentProcess(), GetCurrentThread(), GetCurrentProcess(), &self, 0, FALSE, DUPLICATE_SAME_ACCESS );
    spin = 1; t = CreateThread( NULL, 0, suspender, self, 0, NULL );
    /* a loop that FEX translates into a single block, starting with an instruction that has no side effects */
    { int n = 0; __asm__ volatile( "1: addl $1,%0; cmpl $0,%1; jne 1b" : "+r"(n) : "m"(spin) : "cc" ); }
    WaitForSingleObject( t, INFINITE ); CloseHandle( t ); CloseHandle( self );
}

static double value = 1.25;
static void check( const char *name, void (*func)(void), WORD cw, DWORD mxcsr, WORD want_cw, DWORD want_mxcsr, int stack )
{
    struct state s = { 0 }; WORD def = 0x27f; DWORD mdef = 0x1f80; int before = in_handler;
    __asm__ volatile( "fninit; fldcw %0; ldmxcsr %1" :: "m"(cw), "m"(mxcsr) );
    if (stack) __asm__ volatile( "fldl %0" :: "m"(value) );
    func();
    __asm__ volatile( "fnstcw %0; stmxcsr %1" : "=m"(s.cw), "=m"(s.mxcsr) );
    if (stack) __asm__ volatile( "fstpl %0" : "=m"(s.st0) );
    __asm__ volatile( "fninit; fldcw %0; ldmxcsr %1" :: "m"(def), "m"(mdef) );
    int bad = s.cw != want_cw || (s.mxcsr & 0xffc0) != want_mxcsr || (stack && s.st0 != value);
#ifdef _WIN64
    /* On ARM64EC the context of RaiseException always has control word 0x27f, and denormals are zero (0x40) can't be seen */
    if (in_handler != before) bad |= (handler_cw != cw && func != do_raise) || (handler_mxcsr & 0xff80) != (mxcsr & 0xff80);
#else
    if (in_handler != before) bad |= handler_cw != cw;
#endif
    if (bad)
    {
        failed++;
        printf( "%-12s cw %04x mxcsr %04x: FAILED, now cw %04x mxcsr %04lx st0 %g, handler saw cw %04x mxcsr %04lx\n", name, cw, (int)mxcsr, s.cw, s.mxcsr, s.st0, handler_cw, handler_mxcsr );
    }
}

static DWORD WINAPI new_thread( void *arg )
{
    WORD cw; DWORD mxcsr; __asm__ volatile( "fnstcw %0; stmxcsr %1" : "=m"(cw), "=m"(mxcsr) );
    if (cw != 0x27f || (mxcsr & 0xffc0) != 0x1f80) failed++, printf( "new thread: FAILED, cw %04x mxcsr %04lx\n", cw, mxcsr );
    return 0;
}

int main( void )
{
    static const WORD cws[] = { 0x27f, 0x37f, 0x07f, 0x67f, 0xb7f }; static const DWORD mxcsrs[] = { 0x1f80, 0x3f80, 0x5f80, 0x7f80, 0x9fc0 };
    static const struct { const char *name; void (*func)(void); int inlined; } what[] = { { "raise", do_raise }, { "illegal", do_illegal, 1 }, { "breakpoint", do_breakpoint, 1 },
        { "access", do_access, 1 }, { "apc", do_apc }, { "syscall", do_syscall }, { "suspend", do_suspend } };
    AddVectoredExceptionHandler( 1, handler );
    WaitForSingleObject( CreateThread( NULL, 0, new_thread, NULL, 0, NULL ), INFINITE );
    for (int w = 0; w < ARRAYSIZE( what ); w++)
    {
        int old = failed;
        for (int i = 0; i < 5; i++) for (int stack = 0; stack < (what[w].inlined ? 2 : 1); stack++) check( what[w].name, what[w].func, cws[i], mxcsrs[i], cws[i], mxcsrs[i], stack );
        printf( "%-12s %s\n", what[w].name, failed == old ? "ok" : "FAILED" ); fflush( stdout );
    }
    change = 1; check( "changed", do_illegal, 0x27f, 0x1f80, 0x0c7f, 0x7f80, 0 ); change = 0;
    printf( "%s: %d failures\n", failed ? "FAILED" : "PASSED", failed );
    return failed != 0;
}
