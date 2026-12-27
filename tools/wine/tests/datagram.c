/* The control messages that arrive with a datagram: a socket that asked for TOS, ECN, TTL or the address it was sent to
 * has to get them, on 127.0.0.1 and ::1. Steam's networking library complains when nothing comes. */
#include <winsock2.h>
#include <ws2tcpip.h>
#include <mswsock.h>
#include <stdio.h>
#ifndef IP_RECVECN
#define IP_RECVECN 50
#endif
#ifndef IP_ECN
#define IP_ECN 50
#endif
#ifndef IPV6_RECVECN
#define IPV6_RECVECN 50
#endif
#ifndef IPV6_ECN
#define IPV6_ECN 50
#endif

static int failures;
#define CHECK( ok, ... ) do { if (!(ok)) { failures++; printf( __VA_ARGS__ ); puts( "" ); } } while (0)

static const struct wanted { int option, type; const char *name; } v4[] = { { IP_RECVECN, IP_ECN, "ECN" }, { IP_RECVTOS, IP_TOS, "TOS" },
    { IP_PKTINFO, IP_PKTINFO, "PKTINFO" }, { IP_RECVTTL, IP_TTL, "TTL" } },
    v6[] = { { IPV6_RECVECN, IPV6_ECN, "ECN" }, { IPV6_RECVTCLASS, IPV6_TCLASS, "TCLASS" },
    { IPV6_PKTINFO, IPV6_PKTINFO, "PKTINFO" }, { IPV6_HOPLIMIT, IPV6_HOPLIMIT, "HOPLIMIT" } };

static void test( int family )
{
    const struct wanted *wanted = family == AF_INET ? v4 : v6;
    int level = family == AF_INET ? IPPROTO_IP : IPPROTO_IPV6, version = family == AF_INET ? 4 : 6;
    GUID guid = WSAID_WSARECVMSG;
    LPFN_WSARECVMSG receive;
    SOCKADDR_STORAGE address = { family }, from;
    int length = family == AF_INET ? sizeof(SOCKADDR_IN) : sizeof(SOCKADDR_IN6);
    DWORD on = 1, timeout = 2000, size;
    SOCKET s = socket( family, SOCK_DGRAM, 0 );

    if (family == AF_INET) ((SOCKADDR_IN *)&address)->sin_addr.s_addr = htonl( INADDR_LOOPBACK );
    else ((SOCKADDR_IN6 *)&address)->sin6_addr.s6_addr[15] = 1;
    CHECK( !bind( s, (void *)&address, length ), "v%d: bind: error %d", version, WSAGetLastError() );
    getsockname( s, (void *)&address, &length );
    setsockopt( s, SOL_SOCKET, SO_RCVTIMEO, (char *)&timeout, sizeof(timeout) );
    WSAIoctl( s, SIO_GET_EXTENSION_FUNCTION_POINTER, &guid, sizeof(guid), &receive, sizeof(receive), &size, NULL, NULL );

    for (int asked = 1; asked <= 4; asked++)
    {
        char data[16], control[512];
        WSABUF buffer = { sizeof(data), data };
        WSAMSG msg = { (void *)&from, sizeof(from), &buffer, 1, { sizeof(control), control }, 0 };
        int got[4] = {0};

        CHECK( !setsockopt( s, level, wanted[asked - 1].option, (char *)&on, sizeof(on) ), "v%d: asking for %s: error %d", version,
               wanted[asked - 1].name, WSAGetLastError() );
        sendto( s, "x", 1, 0, (void *)&address, length );
        if (receive( s, &msg, &size, NULL, NULL )) { CHECK( 0, "v%d: WSARecvMsg: error %d", version, WSAGetLastError() ); break; }
        for (WSACMSGHDR *c = WSA_CMSG_FIRSTHDR( &msg ); c; c = WSA_CMSG_NXTHDR( &msg, c ))
        {
            int value = *(int *)WSA_CMSG_DATA( c ), known = 0;
            for (int i = 0; i < 4; i++) if (c->cmsg_level == level && c->cmsg_type == wanted[i].type) { got[i]++; known = 1; }
            CHECK( known, "v%d: message %d of level %d", version, c->cmsg_type, c->cmsg_level );
            if (c->cmsg_type == wanted[3].type) CHECK( value > 0 && value < 256, "v%d: %s is %d", version, wanted[3].name, value );
            if (c->cmsg_type == IP_PKTINFO)  /* the same number for IPv6 */
            {
                if (family == AF_INET) CHECK( value == htonl( INADDR_LOOPBACK ) && ((IN_PKTINFO *)WSA_CMSG_DATA( c ))->ipi_ifindex, "v4: wrong PKTINFO" );
                else CHECK( IN6_IS_ADDR_LOOPBACK( &((IN6_PKTINFO *)WSA_CMSG_DATA( c ))->ipi6_addr ) && ((IN6_PKTINFO *)WSA_CMSG_DATA( c ))->ipi6_ifindex, "v6: wrong PKTINFO" );
            }
        }
        for (int i = 0; i < 4; i++) CHECK( got[i] == (i < asked), "v%d: %s came %d times after asking for %d kinds", version, wanted[i].name, got[i], asked );
    }
    closesocket( s );
}

int main(void)
{
    WSADATA data;
    WSAStartup( 0x202, &data );
    /* Many times: whether the datagram is there before the call or comes during it takes another way through Wine. */
    for (int i = 0; i < 100 && !failures; i++)
    {
        test( AF_INET );
        test( AF_INET6 );
    }
    if (!failures) puts( "datagram ok" );
    return failures != 0;
}
