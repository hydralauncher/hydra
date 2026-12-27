/* Runs LevelGen.dll on the Mono of a Unity game, and is its engine: internal calls that take locks, allocate and
 * compute with floats, as a script's calls into UnityPlayer.dll do. Nothing of the game is changed or started.
 *
 * host.exe <game folder> <LevelGen.dll> [levels=12] [rooms=1500] [threads=3] [incremental=1] [retained objects=400000]
 * host.exe <game folder> <LevelGen.dll> micro [scale]            the table of Mono's primitives
 * host.exe <game folder> <LevelGen.dll> jit [assembly] [count]   first runs of code: an assembly's methods compiled
 *                                                               ("" for none), and count (3000) new methods */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <float.h>

typedef struct { float x, y, z; } vec3;
typedef struct { float x, y, z, w; } quat;
typedef struct { vec3 min, max; } box;
struct object { float matrix[16]; vec3 position; int template; struct object *next, *prev; void *extra; };

static CRITICAL_SECTION scene_lock; static SRWLOCK physics_lock = SRWLOCK_INIT;
static struct object *objects; static DWORD tls; static HANDLE heap; static int frame;
static box colliders[64]; static int collider_count;

static void check_thread(void) { if (!TlsGetValue( tls )) TlsSetValue( tls, (void *)(ULONG_PTR)GetCurrentThreadId() ); }

static struct object *instantiate( int template, float x, float y, float z )
{
    struct object *o;
    check_thread();
    EnterCriticalSection( &scene_lock );
    o = HeapAlloc( heap, HEAP_ZERO_MEMORY, sizeof(*o) );
    o->extra = HeapAlloc( heap, 0, 32 + (template & 7) * 48 );
    o->template = template; o->position.x = x; o->position.y = y; o->position.z = z;
    o->matrix[0] = o->matrix[5] = o->matrix[10] = o->matrix[15] = 1.0f;
    o->next = objects; if (objects) objects->prev = o; objects = o;
    LeaveCriticalSection( &scene_lock );
    return o;
}

static void set_transform( struct object *o, const vec3 *p, const quat *q )
{
    float x2 = q->x * 2, y2 = q->y * 2, z2 = q->z * 2, *m = o->matrix;
    check_thread();
    EnterCriticalSection( &scene_lock );
    m[0] = 1 - (q->y * y2 + q->z * z2); m[1] = q->x * y2 + q->w * z2; m[2] = q->x * z2 - q->w * y2;
    m[4] = q->x * y2 - q->w * z2; m[5] = 1 - (q->x * x2 + q->z * z2); m[6] = q->y * z2 + q->w * x2;
    m[8] = q->x * z2 + q->w * y2; m[9] = q->y * z2 - q->w * x2; m[10] = 1 - (q->x * x2 + q->y * y2);
    m[12] = p->x; m[13] = p->y; m[14] = p->z; o->position = *p;
    LeaveCriticalSection( &scene_lock );
}

static void get_position( struct object *o, vec3 *p ) { check_thread(); *p = o->position; }

static int overlap_box( const box *b )
{
    int hits = 0;
    check_thread();
    AcquireSRWLockShared( &physics_lock );
    for (int i = 0; i < collider_count; i++)
    {
        const box *c = &colliders[i];
        hits += b->min.x < c->max.x && b->max.x > c->min.x && b->min.y < c->max.y && b->max.y > c->min.y
                && b->min.z < c->max.z && b->max.z > c->min.z;
    }
    ReleaseSRWLockShared( &physics_lock );
    return hits;
}

static void destroy( struct object *o )
{
    check_thread();
    EnterCriticalSection( &scene_lock );
    if (o->prev) o->prev->next = o->next; else objects = o->next;
    if (o->next) o->next->prev = o->prev;
    HeapFree( heap, 0, o->extra ); HeapFree( heap, 0, o );
    LeaveCriticalSection( &scene_lock );
}

static int frame_count(void) { return frame; }

#define MONO(ret, name, args) static ret (*name) args;
MONO( void, mono_set_assemblies_path, (const char *) ) MONO( void, mono_set_config_dir, (const char *) )
MONO( void, mono_config_parse, (const char *) )
MONO( void *, mono_jit_init_version, (const char *, const char *) ) MONO( void *, mono_domain_assembly_open, (void *, const char *) )
MONO( void *, mono_assembly_get_image, (void *) ) MONO( void *, mono_class_from_name, (void *, const char *, const char *) )
MONO( void *, mono_class_get_method_from_name, (void *, const char *, int) )
MONO( void *, mono_runtime_invoke, (void *, void *, void **, void **) ) MONO( void *, mono_object_unbox, (void *) )
MONO( void, mono_add_internal_call, (const char *, const void *) ) MONO( void, mono_gc_set_incremental, (int) )
MONO( void, mono_gc_set_max_time_slice_ns, (long long) ) MONO( int, mono_gc_collection_count, (int) )
MONO( void *, mono_string_new, (void *, const char *) ) MONO( long long, mono_gc_get_heap_size, (void) ) MONO( void, mono_thread_set_main, (void *) ) MONO( void *, mono_thread_current, (void) )

int main( int argc, char **argv )
{
    char path[1024]; HMODULE mono; void *domain, *assembly, *image, *class, *method, *result, *exc = NULL, *args[4];
    int levels = argc > 3 ? atoi( argv[3] ) : 12, rooms = argc > 4 ? atoi( argv[4] ) : 1500, threads = argc > 5 ? atoi( argv[5] ) : 3;
    int incremental = argc > 6 ? atoi( argv[6] ) : 1, retain = argc > 7 ? atoi( argv[7] ) : 400000;

    /* MinGW's startup code leaves the x87 at 64-bit precision, where programs built with Microsoft's compiler and all
     * new threads compute with 53 bits. _controlfp does not change that in a 64-bit process. */
    { unsigned short cw = 0x27f; __asm__( "fldcw %0" : : "m" (cw) ); }
    if (argc < 3) { printf( "usage: host <game folder> <LevelGen.dll> [levels] [rooms] [threads] [incremental] [retained objects]\n" ); return 2; }
    snprintf( path, sizeof(path), "%s\\MonoBleedingEdge\\EmbedRuntime\\mono-2.0-bdwgc.dll", argv[1] );
    if (!(mono = LoadLibraryA( path ))) { printf( "cannot load %s: %lu\n", path, GetLastError() ); return 2; }
#define GET(name) if (!(name = (void *)GetProcAddress( mono, #name ))) { printf( "no %s\n", #name ); return 2; }
    GET( mono_set_assemblies_path ) GET( mono_set_config_dir ) GET( mono_config_parse ) GET( mono_jit_init_version )
    GET( mono_domain_assembly_open ) GET( mono_assembly_get_image ) GET( mono_class_from_name ) GET( mono_class_get_method_from_name )
    GET( mono_runtime_invoke ) GET( mono_object_unbox ) GET( mono_add_internal_call ) GET( mono_gc_set_incremental )
    GET( mono_gc_set_max_time_slice_ns ) GET( mono_gc_collection_count ) GET( mono_gc_get_heap_size ) GET( mono_thread_set_main )
    GET( mono_thread_current ) GET( mono_string_new )

    {   /* the folder of Managed is <game>\<name>_Data\Managed */
        WIN32_FIND_DATAA find; HANDLE h; char pattern[1024];
        snprintf( pattern, sizeof(pattern), "%s\\*_Data", argv[1] );
        if ((h = FindFirstFileA( pattern, &find )) == INVALID_HANDLE_VALUE) { printf( "no data folder in %s\n", argv[1] ); return 2; }
        FindClose( h );
        snprintf( path, sizeof(path), "%s\\%s\\Managed", argv[1], find.cFileName );
    }
    mono_set_assemblies_path( path );
    snprintf( path, sizeof(path), "%s\\MonoBleedingEdge\\etc", argv[1] );
    mono_set_config_dir( path ); mono_config_parse( NULL );
    /* As UnityPlayer does when boot.config has gc-max-time-slice. */
    if (incremental) { mono_gc_set_incremental( 1 ); mono_gc_set_max_time_slice_ns( 3000000 ); }
    if (!(domain = mono_jit_init_version( "levelgen", "v4.0.30319" ))) { printf( "mono did not start\n" ); return 2; }
    mono_thread_set_main( mono_thread_current() );

    InitializeCriticalSection( &scene_lock ); tls = TlsAlloc(); heap = GetProcessHeap();
    for (collider_count = 0; collider_count < 24; collider_count++)
    {
        box *c = &colliders[collider_count]; float at = 400.0f + collider_count * 37.0f;
        c->min.x = at; c->min.y = -8; c->min.z = -at; c->max.x = at + 30; c->max.y = 8; c->max.z = -at + 30;
    }
    mono_add_internal_call( "Engine::Instantiate", instantiate ); mono_add_internal_call( "Engine::SetTransform", set_transform );
    mono_add_internal_call( "Engine::GetPosition", get_position ); mono_add_internal_call( "Engine::OverlapBox", overlap_box );
    mono_add_internal_call( "Engine::Destroy", destroy ); mono_add_internal_call( "Engine::FrameCount", frame_count );

    if (!(assembly = mono_domain_assembly_open( domain, argv[2] ))) { printf( "cannot open %s\n", argv[2] ); return 2; }
    image = mono_assembly_get_image( assembly );
    if (!(class = mono_class_from_name( image, "", "Program" )) || !(method = mono_class_get_method_from_name( class, "Run", 4 )))
    { printf( "no Program.Run\n" ); return 2; }
    if (!strcmp( argv[3] ? argv[3] : "", "micro" ))
    {
        int scale = argc > 4 ? atoi( argv[4] ) : 1;
        if (!(method = mono_class_get_method_from_name( class, "Micro", 1 ))) { printf( "no Program.Micro\n" ); return 2; }
        args[0] = &scale; mono_runtime_invoke( method, NULL, args, &exc );
        if (exc) printf( "Program.Micro raised an exception\n" );
        fflush( stdout ); TerminateProcess( GetCurrentProcess(), exc != NULL );
    }
    if (!strcmp( argv[3] ? argv[3] : "", "jit" ))
    {
        int count = argc > 5 ? atoi( argv[5] ) : 3000;
        if (!(method = mono_class_get_method_from_name( class, "Jit", 2 ))) { printf( "no Program.Jit\n" ); return 2; }
        args[0] = mono_string_new( domain, argc > 4 ? argv[4] : "" ); args[1] = &count; mono_runtime_invoke( method, NULL, args, &exc );
        if (exc) printf( "Program.Jit raised an exception\n" );
        fflush( stdout ); TerminateProcess( GetCurrentProcess(), exc != NULL );
    }
    args[0] = &levels; args[1] = &rooms; args[2] = &threads; args[3] = &retain;
    result = mono_runtime_invoke( method, NULL, args, &exc );
    if (exc || !result) { printf( "Program.Run raised an exception\n" ); return 1; }
    printf( "checksum %.3f, %d collections, heap %lld MB\n", *(double *)mono_object_unbox( result ),
            mono_gc_collection_count( 0 ), mono_gc_get_heap_size() >> 20 );
    fflush( stdout );
    TerminateProcess( GetCurrentProcess(), 0 ); /* as a game that is closed: no orderly shutdown of Mono */
    return 0;
}
