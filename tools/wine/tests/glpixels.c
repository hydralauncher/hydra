/* OpenGL results must not depend on how a call reaches the host: draws a few scenes the ways old and new games do
 * (immediate mode, client arrays, textures and their updates, buffer objects written through glBufferSubData and
 * glMapBuffer, a GLSL program, state queries and errors), reads the pixels back, and prints one line per scene with a
 * hash. Two runs must print the same text: compare a run with an option on against one with it off.
 *
 * glpixels.exe [rounds]   opens a 256x256 window for a moment; rounds (default 20) repeats every scene, and a hash
 *                         that changes between rounds is reported as a failure by itself; exit code 1 then
 */
#include <windows.h>
#include <GL/gl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>

#define W 256
#define H 256
#ifndef GL_ARRAY_BUFFER
#define GL_ARRAY_BUFFER 0x8892
#define GL_STATIC_DRAW 0x88E4
#define GL_DYNAMIC_DRAW 0x88E8
#define GL_WRITE_ONLY 0x88B9
#define GL_FRAGMENT_SHADER 0x8B30
#define GL_VERTEX_SHADER 0x8B31
#define GL_COMPILE_STATUS 0x8B81
#define GL_LINK_STATUS 0x8B82
#define GL_BGRA 0x80E1
#define GL_CLAMP_TO_EDGE 0x812F
#endif
typedef ptrdiff_t glsizeiptr;

static void (WINAPI *pglGenBuffers)( GLsizei, GLuint * );
static void (WINAPI *pglBindBuffer)( GLenum, GLuint );
static void (WINAPI *pglBufferData)( GLenum, glsizeiptr, const void *, GLenum );
static void (WINAPI *pglBufferSubData)( GLenum, glsizeiptr, glsizeiptr, const void * );
static void *(WINAPI *pglMapBuffer)( GLenum, GLenum );
static GLboolean (WINAPI *pglUnmapBuffer)( GLenum );
static void (WINAPI *pglDeleteBuffers)( GLsizei, const GLuint * );
static GLuint (WINAPI *pglCreateShader)( GLenum );
static void (WINAPI *pglShaderSource)( GLuint, GLsizei, const char **, const GLint * );
static void (WINAPI *pglCompileShader)( GLuint );
static void (WINAPI *pglGetShaderiv)( GLuint, GLenum, GLint * );
static GLuint (WINAPI *pglCreateProgram)(void);
static void (WINAPI *pglAttachShader)( GLuint, GLuint );
static void (WINAPI *pglLinkProgram)( GLuint );
static void (WINAPI *pglGetProgramiv)( GLuint, GLenum, GLint * );
static void (WINAPI *pglUseProgram)( GLuint );
static GLint (WINAPI *pglGetUniformLocation)( GLuint, const char * );
static void (WINAPI *pglUniform4f)( GLint, GLfloat, GLfloat, GLfloat, GLfloat );
static void (WINAPI *pglUniform1f)( GLint, GLfloat );

static int failed;
static uint8_t pixels[W * H * 4];
static uint32_t rng;
static uint32_t rnd(void) { rng = rng * 1664525 + 1013904223; return rng >> 8; }
static float frnd(void) { return (rnd() & 0xffff) / 32768.0f - 1.0f; }

static uint64_t hash_pixels(void)
{
    uint64_t h = 1469598103934665603ull;
    glFinish();
    glReadPixels( 0, 0, W, H, GL_RGBA, GL_UNSIGNED_BYTE, pixels );
    for (int i = 0; i < W * H * 4; i++) h = (h ^ pixels[i]) * 1099511628211ull;
    return h;
}

static void begin_scene( uint32_t seed )
{
    rng = seed;
    glViewport( 0, 0, W, H );
    glClearColor( 0.1f, 0.2f, 0.3f, 1.0f );
    glClear( GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT );
    glMatrixMode( GL_PROJECTION ); glLoadIdentity();
    glMatrixMode( GL_MODELVIEW ); glLoadIdentity();
    glDisable( GL_TEXTURE_2D ); glDisable( GL_BLEND ); glDisable( GL_DEPTH_TEST );
}

/* Thousands of small calls, as the fixed pipeline is used */
static uint64_t scene_immediate(void)
{
    begin_scene( 1 );
    glEnable( GL_DEPTH_TEST );
    for (int i = 0; i < 400; i++)
    {
        glPushMatrix();
        glTranslatef( frnd() * 0.8f, frnd() * 0.8f, frnd() * 0.5f );
        glRotatef( (float)(rnd() % 360), 0, 0, 1 );
        glBegin( GL_TRIANGLES );
        for (int v = 0; v < 6; v++) { glColor3ub( rnd(), rnd(), rnd() ); glVertex3f( frnd() * 0.2f, frnd() * 0.2f, 0 ); }
        glEnd();
        glPopMatrix();
    }
    return hash_pixels();
}

/* Vertices that stay in the program's memory until the draw */
static uint64_t scene_arrays(void)
{
    static float xy[3000 * 2]; static uint8_t rgba[3000 * 4];
    begin_scene( 2 );
    for (int i = 0; i < 3000; i++) { xy[i * 2] = frnd(); xy[i * 2 + 1] = frnd(); rgba[i * 4] = rnd(); rgba[i * 4 + 1] = rnd(); rgba[i * 4 + 2] = rnd(); rgba[i * 4 + 3] = 128 + rnd() % 128; }
    glEnable( GL_BLEND ); glBlendFunc( GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA );
    glEnableClientState( GL_VERTEX_ARRAY ); glEnableClientState( GL_COLOR_ARRAY );
    glVertexPointer( 2, GL_FLOAT, 0, xy ); glColorPointer( 4, GL_UNSIGNED_BYTE, 0, rgba );
    for (int i = 0; i < 100; i++)
    {
        glDrawArrays( GL_TRIANGLES, i * 30, 30 );
        xy[(i + 1) * 60 % 6000] += 0.25f;       /* changed between draws: the draw must have read it already */
    }
    glDisableClientState( GL_VERTEX_ARRAY ); glDisableClientState( GL_COLOR_ARRAY );
    return hash_pixels();
}

/* Textures filled and updated from memory that is written again right after the call */
static uint64_t scene_textures(void)
{
    static uint32_t image[256 * 256]; GLuint tex[4];
    begin_scene( 3 );
    glEnable( GL_TEXTURE_2D );
    glGenTextures( 4, tex );
    glPixelStorei( GL_UNPACK_ALIGNMENT, 1 );
    for (int t = 0; t < 4; t++)
    {
        for (int i = 0; i < 256 * 256; i++) image[i] = rnd() | 0xff000000u;
        glBindTexture( GL_TEXTURE_2D, tex[t] );
        glTexParameteri( GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST ); glTexParameteri( GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST );
        glTexImage2D( GL_TEXTURE_2D, 0, GL_RGBA, 256, 256, 0, t & 1 ? GL_BGRA : GL_RGBA, GL_UNSIGNED_BYTE, image );
        memset( image, 0, sizeof(image) );
        for (int u = 0; u < 50; u++)
        {
            int x = rnd() % 240, y = rnd() % 240, w = 1 + rnd() % 16, h = 1 + rnd() % 16;
            for (int i = 0; i < w * h; i++) image[i] = rnd() | 0xff000000u;
            glTexSubImage2D( GL_TEXTURE_2D, 0, x, y, w, h, GL_RGBA, GL_UNSIGNED_BYTE, image );
            image[0] = 0;
        }
        glBegin( GL_QUADS );
        glColor3f( 1, 1, 1 );
        glTexCoord2f( 0, 0 ); glVertex2f( -1 + (t & 1), -1 + (t >> 1) );
        glTexCoord2f( 1, 0 ); glVertex2f( 0 + (t & 1), -1 + (t >> 1) );
        glTexCoord2f( 1, 1 ); glVertex2f( 0 + (t & 1), 0 + (t >> 1) );
        glTexCoord2f( 0, 1 ); glVertex2f( -1 + (t & 1), 0 + (t >> 1) );
        glEnd();
    }
    glDeleteTextures( 4, tex );
    return hash_pixels();
}

/* Buffer objects: filled at creation, updated in parts, and written through a mapping */
static uint64_t scene_buffers(void)
{
    static float data[6000 * 2]; GLuint buf[2]; float *map;
    begin_scene( 4 );
    if (!pglGenBuffers || !pglMapBuffer) return 0;
    for (int i = 0; i < 12000; i++) data[i] = frnd();
    pglGenBuffers( 2, buf );
    pglBindBuffer( GL_ARRAY_BUFFER, buf[0] );
    pglBufferData( GL_ARRAY_BUFFER, sizeof(data), data, GL_STATIC_DRAW );
    memset( data, 0, sizeof(data) );
    for (int i = 0; i < 200; i++)
    {
        float part[12]; for (int k = 0; k < 12; k++) part[k] = frnd() * 0.5f;
        pglBufferSubData( GL_ARRAY_BUFFER, (rnd() % 990) * 48, sizeof(part), part );
    }
    glEnableClientState( GL_VERTEX_ARRAY );
    glVertexPointer( 2, GL_FLOAT, 0, NULL );
    glColor3f( 0.9f, 0.6f, 0.1f );
    glDrawArrays( GL_TRIANGLES, 0, 3000 );

    pglBindBuffer( GL_ARRAY_BUFFER, buf[1] );
    pglBufferData( GL_ARRAY_BUFFER, sizeof(data), NULL, GL_DYNAMIC_DRAW );
    for (int r = 0; r < 20; r++)
    {
        if (!(map = pglMapBuffer( GL_ARRAY_BUFFER, GL_WRITE_ONLY ))) { printf( "FAIL glMapBuffer\n" ); failed = 1; break; }
        for (int i = 0; i < 12000; i++) map[i] = frnd() * 0.7f;
        if (!pglUnmapBuffer( GL_ARRAY_BUFFER )) { printf( "FAIL glUnmapBuffer\n" ); failed = 1; }
        glVertexPointer( 2, GL_FLOAT, 0, NULL );
        glColor3ub( rnd(), rnd(), rnd() );
        glDrawArrays( GL_TRIANGLES, r * 300, 300 );
    }
    glDisableClientState( GL_VERTEX_ARRAY );
    pglBindBuffer( GL_ARRAY_BUFFER, 0 );
    pglDeleteBuffers( 2, buf );
    return hash_pixels();
}

/* A GLSL program with uniforms that change between draws */
static GLuint program; static GLint u_tint, u_scale;
static void make_program(void)
{
    static const char *vs = "uniform float scale; varying vec2 p; void main() { p = gl_Vertex.xy; gl_Position = vec4( gl_Vertex.xy * scale, 0.0, 1.0 ); }";
    static const char *fs = "uniform vec4 tint; varying vec2 p; void main() { gl_FragColor = vec4( fract( p.x * 7.0 ), fract( p.y * 5.0 ), 0.5, 1.0 ) * tint; }";
    GLuint v, f; GLint ok = 0;
    if (!pglCreateShader) return;
    v = pglCreateShader( GL_VERTEX_SHADER ); pglShaderSource( v, 1, &vs, NULL ); pglCompileShader( v ); pglGetShaderiv( v, GL_COMPILE_STATUS, &ok );
    if (!ok) { printf( "FAIL vertex shader\n" ); failed = 1; return; }
    f = pglCreateShader( GL_FRAGMENT_SHADER ); pglShaderSource( f, 1, &fs, NULL ); pglCompileShader( f ); pglGetShaderiv( f, GL_COMPILE_STATUS, &ok );
    if (!ok) { printf( "FAIL fragment shader\n" ); failed = 1; return; }
    program = pglCreateProgram(); pglAttachShader( program, v ); pglAttachShader( program, f ); pglLinkProgram( program ); pglGetProgramiv( program, GL_LINK_STATUS, &ok );
    if (!ok) { printf( "FAIL link\n" ); failed = 1; program = 0; return; }
    u_tint = pglGetUniformLocation( program, "tint" ); u_scale = pglGetUniformLocation( program, "scale" );
}
static uint64_t scene_shader(void)
{
    begin_scene( 5 );
    if (!program) return 0;
    pglUseProgram( program );
    for (int i = 0; i < 300; i++)
    {
        pglUniform4f( u_tint, (rnd() & 255) / 255.0f, (rnd() & 255) / 255.0f, (rnd() & 255) / 255.0f, 1.0f );
        pglUniform1f( u_scale, 0.2f + (rnd() & 255) / 320.0f );
        glBegin( GL_TRIANGLES ); for (int v = 0; v < 3; v++) glVertex2f( frnd(), frnd() ); glEnd();
    }
    pglUseProgram( 0 );
    return hash_pixels();
}

/* What the program is told back: state, errors, and their order */
static uint64_t scene_state(void)
{
    uint64_t h = 1469598103934665603ull; GLint iv[4]; GLfloat fv[16]; GLenum e;
#define MIX( x ) h = (h ^ (uint64_t)(x)) * 1099511628211ull
    begin_scene( 6 );
    while (glGetError()) ;
    for (int i = 0; i < 200; i++)
    {
        glMatrixMode( GL_MODELVIEW ); glLoadIdentity(); glTranslatef( (float)i, 2, 3 ); glScalef( 2, 2, 2 );
        glGetFloatv( GL_MODELVIEW_MATRIX, fv ); for (int k = 0; k < 16; k++) MIX( (int)(fv[k] * 16) );
        glViewport( i, i + 1, 100 + i, 50 + i ); glGetIntegerv( GL_VIEWPORT, iv ); for (int k = 0; k < 4; k++) MIX( iv[k] );
        if (i & 1) glEnable( GL_SCISSOR_TEST ); else glDisable( GL_SCISSOR_TEST );
        MIX( glIsEnabled( GL_SCISSOR_TEST ) );
        MIX( glGetError() );
        glEnable( 0x1234 ); glMatrixMode( 0x4321 );             /* two errors: the first one is kept */
        e = glGetError(); MIX( e ); if (e != GL_INVALID_ENUM) { printf( "FAIL error is %#x\n", e ); failed = 1; }
        MIX( glGetError() );
        glBegin( GL_TRIANGLES ); glVertex2f( 0, 0 ); glEnd();
        glPopMatrix();                                          /* underflow */
        e = glGetError(); MIX( e ); if (e != GL_STACK_UNDERFLOW) { printf( "FAIL underflow is %#x\n", e ); failed = 1; }
    }
    glDisable( GL_SCISSOR_TEST );
    return h;
}

int main( int argc, char **argv )
{
    static const struct { const char *name; uint64_t (*f)(void); } scenes[] =
    {
        { "immediate mode", scene_immediate }, { "client arrays", scene_arrays }, { "textures", scene_textures },
        { "buffer objects", scene_buffers }, { "GLSL program", scene_shader }, { "state and errors", scene_state },
    };
    PIXELFORMATDESCRIPTOR pfd = { sizeof(pfd), 1, PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER, PFD_TYPE_RGBA, 32 };
    int rounds = argc > 1 ? atoi( argv[1] ) : 20; uint64_t first[6]; LARGE_INTEGER f, t0, t1;
    HWND win; HDC dc; HGLRC rc; RECT r = { 0, 0, W, H };

    setvbuf( stdout, NULL, _IONBF, 0 );
    pfd.cDepthBits = 24;
    AdjustWindowRect( &r, WS_OVERLAPPEDWINDOW, FALSE );
    win = CreateWindowA( "static", "glpixels", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 40, 40, r.right - r.left, r.bottom - r.top, NULL, NULL, NULL, NULL );
    dc = GetDC( win );
    if (!SetPixelFormat( dc, ChoosePixelFormat( dc, &pfd ), &pfd ) || !(rc = wglCreateContext( dc )) || !wglMakeCurrent( dc, rc ))
    {
        printf( "no OpenGL context: %lu\n", GetLastError() ); return 2;
    }
#define GET( n ) p##n = (void *)wglGetProcAddress( #n )
    GET( glGenBuffers ); GET( glBindBuffer ); GET( glBufferData ); GET( glBufferSubData ); GET( glMapBuffer ); GET( glUnmapBuffer ); GET( glDeleteBuffers );
    GET( glCreateShader ); GET( glShaderSource ); GET( glCompileShader ); GET( glGetShaderiv ); GET( glCreateProgram ); GET( glAttachShader );
    GET( glLinkProgram ); GET( glGetProgramiv ); GET( glUseProgram ); GET( glGetUniformLocation ); GET( glUniform4f ); GET( glUniform1f );
    printf( "renderer: %s, version %s\n", glGetString( GL_RENDERER ), glGetString( GL_VERSION ) );
    make_program();
    glDrawBuffer( GL_BACK ); glReadBuffer( GL_BACK );

    QueryPerformanceFrequency( &f ); QueryPerformanceCounter( &t0 );
    for (int round = 0; round < rounds; round++)
    {
        MSG msg;
        while (PeekMessageA( &msg, NULL, 0, 0, PM_REMOVE )) DispatchMessageA( &msg );
        for (int i = 0; i < 6; i++)
        {
            uint64_t h = scenes[i].f();
            if (!round) first[i] = h;
            else if (h != first[i]) { printf( "FAIL %s: round %d gives %016llx, first %016llx\n", scenes[i].name, round, (unsigned long long)h, (unsigned long long)first[i] ); failed = 1; }
        }
        SwapBuffers( dc );
    }
    QueryPerformanceCounter( &t1 );
    for (int i = 0; i < 6; i++) printf( "%-18s %016llx\n", scenes[i].name, (unsigned long long)first[i] );
    fprintf( stderr, "%.1f ms a round\n", (t1.QuadPart - t0.QuadPart) * 1000.0 / f.QuadPart / rounds );
    printf( failed ? "FAILED\n" : "all rounds agree\n" );
    wglMakeCurrent( NULL, NULL ); wglDeleteContext( rc ); ReleaseDC( win, dc ); DestroyWindow( win );
    return failed;
}
