/* What the launchers of games need from Wine. The program starts copies of itself under their names; none of them is run. */
#include <winsock2.h>
#include <windows.h>
#include <aclapi.h>
#include <stdio.h>
#include <string.h>

static char dir[MAX_PATH];

/* 1: the administrators own the file and all users may write to it */
static int shared( const char *file )
{
    PSID owner; PACL dacl; PSECURITY_DESCRIPTOR sd;
    BYTE admins[SECURITY_MAX_SID_SIZE]; DWORD size = sizeof(admins);
    int found = 0;

    if (GetNamedSecurityInfoA( file, SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION, &owner, NULL, &dacl, NULL, &sd )) return -1;
    CreateWellKnownSid( WinBuiltinAdministratorsSid, NULL, admins, &size );
    for (int i = 0; dacl && i < dacl->AceCount; i++)
    {
        ACCESS_ALLOWED_ACE *ace;
        if (!GetAce( dacl, i, (void **)&ace ) || ace->Header.AceType != ACCESS_ALLOWED_ACE_TYPE || ace->Mask != FILE_ALL_ACCESS) continue;
        if (IsWellKnownSid( &ace->SidStart, WinBuiltinAdministratorsSid )) found |= 1;
        if (IsWellKnownSid( &ace->SidStart, WinBuiltinUsersSid )) found |= 2;
        if (IsWellKnownSid( &ace->SidStart, WinInteractiveSid )) found |= 4;
    }
    found = EqualSid( owner, admins ) && found == 7;
    LocalFree( sd );
    return found;
}

/* Blocks of 56 bytes follow each other every 64 bytes, unless there are spare bytes behind them. */
static int spare_bytes(void)
{
    HANDLE heap = HeapCreate( 0, 0, 0 );
    char *last = HeapAlloc( heap, 0, 56 ), *next;
    SIZE_T least = ~(SIZE_T)0;

    for (int i = 0; i < 200; i++, last = next)
    {
        next = HeapAlloc( heap, 0, 56 );
        if (next > last && next - last < least) least = next - last;
    }
    HeapDestroy( heap );
    return least > 64;
}

/* bits: 1 default desktop, 2 files that all users share, 4 the file for SwiftShader, 8 spare bytes behind blocks */
static int child( const char *name )
{
    char desktop[64] = "", json[MAX_PATH], self[MAX_PATH], content[200] = "";
    DWORD size = 0;
    HANDLE file;
    int got = 0;

    GetUserObjectInformationA( GetThreadDesktop( GetCurrentThreadId() ), UOI_NAME, desktop, sizeof(desktop), &size );
    if (!stricmp( desktop, "Default" )) got |= 1;
    GetModuleFileNameA( NULL, self, sizeof(self) );
    if (shared( self ) == 1) got |= 2;
    sprintf( json, "%s\\%s-vk_swiftshader_icd.json", dir, name );
    DeleteFileA( json );
    SetEnvironmentVariableA( "VK_ICD_FILENAMES", json );
    file = CreateFileA( json, GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL );
    if (file != INVALID_HANDLE_VALUE)
    {
        ReadFile( file, content, sizeof(content) - 1, &size, NULL ); CloseHandle( file ); DeleteFileA( json );
        if (strstr( content, "\".\\\\vk_swiftshader.dll\"" )) got |= 4;
    }
    if (spare_bytes()) got |= 8;
    return got;
}

/* The service of a launcher that takes 15 seconds to start and then needs a window. */
static SERVICE_STATUS_HANDLE status_handle;

static void set_status( DWORD state, DWORD error )
{
    SERVICE_STATUS status = { SERVICE_WIN32_OWN_PROCESS, state, 0, error ? ERROR_SERVICE_SPECIFIC_ERROR : 0, error };
    SetServiceStatus( status_handle, &status );
}

static DWORD WINAPI control( DWORD code, DWORD type, void *data, void *context ) { return 0; }

static void WINAPI service_main( DWORD argc, char **argv )
{
    DWORD ours = 98, desktops = 99, pid = 0;
    HWND hwnd;

    status_handle = RegisterServiceCtrlHandlerExA( "hydra-slow", control, NULL );
    set_status( SERVICE_RUNNING, 0 );
    hwnd = CreateWindowA( "static", "service", WS_POPUP, 0, 0, 10, 10, NULL, NULL, NULL, NULL );
    GetWindowThreadProcessId( GetDesktopWindow(), &pid );
    ProcessIdToSessionId( GetCurrentProcessId(), &ours );
    if (!ProcessIdToSessionId( pid, &desktops )) desktops = ours;  /* the desktop process of the last service is just ending */
    set_status( SERVICE_STOPPED, !hwnd ? 1 : ours != desktops ? 2 : 3 );  /* named objects are per session */
}

static int service(void)
{
    char self[MAX_PATH], line[MAX_PATH + 20];
    SC_HANDLE manager = OpenSCManagerA( NULL, NULL, SC_MANAGER_ALL_ACCESS ), service;
    SERVICE_STATUS status = { 0 };
    DWORD error = 0, start = GetTickCount();

    GetModuleFileNameA( NULL, self, sizeof(self) );
    sprintf( line, "\"%s\" service", self );
    service = CreateServiceA( manager, "hydra-slow", NULL, SERVICE_ALL_ACCESS, SERVICE_WIN32_OWN_PROCESS, SERVICE_DEMAND_START, 0, line, NULL, NULL, NULL, NULL, NULL );
    if (!StartServiceA( service, 0, NULL )) error = GetLastError();
    for (int i = 0; !error && i < 100 && QueryServiceStatus( service, &status ) && status.dwCurrentState != SERVICE_STOPPED; i++) Sleep( 100 );
    DeleteService( service ); CloseServiceHandle( service ); CloseServiceHandle( manager );
    printf( "service that starts slowly: error %lu after %lu s, window %lu, should be 0 and 3%s\n", error, (GetTickCount() - start) / 1000,
            status.dwServiceSpecificExitCode, !error && status.dwServiceSpecificExitCode == 3 ? "" : "  FAIL" );
    return error || status.dwServiceSpecificExitCode != 3;
}

static int as( const char *name, int want )
{
    char self[MAX_PATH], copy[MAX_PATH], line[MAX_PATH + 20], desktop[] = "hydra-other";
    STARTUPINFOA si = { sizeof(si), .lpDesktop = desktop };
    PROCESS_INFORMATION pi;
    DWORD got = 99;

    GetModuleFileNameA( NULL, self, sizeof(self) );
    sprintf( copy, "%s\\%s.exe", dir, name ); sprintf( line, "\"%s\" as %s", copy, name );
    CopyFileA( self, copy, FALSE );
    if (CreateProcessA( copy, line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi ))
    {
        WaitForSingleObject( pi.hProcess, 20000 ); GetExitCodeProcess( pi.hProcess, &got );
        CloseHandle( pi.hProcess ); CloseHandle( pi.hThread );
    }
    DeleteFileA( copy );
    printf( "%s: %lu, should be %d%s\n", name, got, want, got == want ? "" : "  FAIL" );
    return got != want;
}

/* a server on another loopback address, and a client */
static int loopback( const char *address )
{
    struct sockaddr_in addr = { .sin_family = AF_INET };
    int len = sizeof(addr), error = 0;
    SOCKET server = socket( AF_INET, SOCK_STREAM, 0 ), client = socket( AF_INET, SOCK_STREAM, 0 ), peer;
    char text[3] = "";

    addr.sin_addr.s_addr = inet_addr( address );
    if (bind( server, (void *)&addr, sizeof(addr) ) || listen( server, 1 )) error = WSAGetLastError();
    getsockname( server, (void *)&addr, &len );
    addr.sin_addr.s_addr = inet_addr( address );
    if (!error && connect( client, (void *)&addr, sizeof(addr) )) error = WSAGetLastError();
    if (!error)
    {
        peer = accept( server, NULL, NULL ); send( client, "ok", 2, 0 ); recv( peer, text, 2, 0 ); closesocket( peer );
    }
    closesocket( client ); closesocket( server );
    printf( "%s: error %d, received \"%s\"%s\n", address, error, text, strcmp( text, "ok" ) ? "  FAIL" : "" );
    return strcmp( text, "ok" ) != 0;
}

int main( int argc, char **argv )
{
    WSADATA wsa;
    int bad = 0;

    GetTempPathA( sizeof(dir) - 20, dir ); strcat( dir, "hydra-launchers" );
    if (argc > 1 && !strcmp( argv[1], "service" ))
    {
        SERVICE_TABLE_ENTRYA table[] = { { "hydra-slow", service_main }, { 0 } };
        Sleep( 15000 );
        return !StartServiceCtrlDispatcherA( table );
    }
    if (argc > 2) return child( argv[2] );
    CreateDirectoryA( dir, NULL );
    CreateDesktopA( "hydra-other", NULL, NULL, 0, GENERIC_ALL, NULL );
    bad += as( "EpicGamesLauncher", 3 );
    bad += as( "upc", 4 );
    bad += as( "UplayWebCore", 4 );
    bad += as( "Agent", 0 );  /* only in the folders of Battle.net */
    bad += as( "Rockstar-Games-Launcher", 8 );
    bad += as( "game", 0 );
    RemoveDirectoryA( dir );
    WSAStartup( 0x202, &wsa );
    bad += loopback( "127.0.0.1" ) + loopback( "127.0.0.2" ) + loopback( "127.1.2.3" );
    bad += service();
    return bad;
}
