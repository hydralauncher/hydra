/* TLS through each of the layers that Windows programs use: WinHTTP, WinINet, and
 * Schannel with a socket. A good server must work and a bad certificate must be
 * refused for the right reason.
 *   tls.exe <ca.der> <port>...  a server on this Mac, see tls-server.py; trusts that CA in this prefix while it runs
 *   tls.exe <host>...           real servers, whose certificates come from the roots of the Mac */
#define SECURITY_WIN32
#define UNICODE
#define SCHANNEL_USE_BLACKLISTS
#include <winsock2.h>
#include <subauth.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <winhttp.h>
#include <schannel.h>
#include <security.h>
#include <wincrypt.h>
#include <stdio.h>

/* wininet.h and winhttp.h cannot be included together */
typedef void *HINET;
__declspec(dllimport) HINET WINAPI InternetOpenW(LPCWSTR, DWORD, LPCWSTR, LPCWSTR, DWORD);
__declspec(dllimport) HINET WINAPI InternetOpenUrlW(HINET, LPCWSTR, LPCWSTR, DWORD, DWORD, DWORD_PTR);
__declspec(dllimport) BOOL WINAPI InternetReadFile(HINET, void *, DWORD, DWORD *);
__declspec(dllimport) BOOL WINAPI InternetCloseHandle(HINET);
__declspec(dllimport) BOOL WINAPI HttpQueryInfoW(HINET, DWORD, void *, DWORD *, DWORD *);

static int failures;
#define REPORT(ok, layer, host, ...) do { int ok_ = (ok); failures += !ok_; \
    printf("%-4s %-9s %-28ls ", ok_ ? "ok" : "FAIL", layer, host); printf(__VA_ARGS__); printf("\n"); fflush(stdout); } while (0)

static const struct { DWORD wininet, policy; const char *what; } bad[] = {
    { 12037 /* SEC_CERT_DATE_INVALID */, CERT_E_EXPIRED, "expired" },
    { 12038 /* SEC_CERT_CN_INVALID */, CERT_E_CN_NO_MATCH, "wrong host" },
    { 12045 /* INVALID_CA */, CERT_E_UNTRUSTEDROOT, "self-signed" },
    { 12057 /* SEC_CERT_REV_FAILED, what Windows says here */, CERT_E_UNTRUSTEDROOT, "unknown issuer" },
};
static int port = 443;

/* 0 and the status and size of the body, or the error */
static DWORD winhttp_get(const WCHAR *host, DWORD *http, DWORD *size)
{
    HINTERNET s = WinHttpOpen(L"hydra-test", WINHTTP_ACCESS_TYPE_NO_PROXY, NULL, NULL, 0), c, r;
    DWORD err = 0, len = sizeof(*http), n; char buf[8192];
    WinHttpSetTimeouts(s, 15000, 15000, 15000, 15000);
    DWORD start = GetTickCount();
    c = WinHttpConnect(s, host, port, 0);
    r = WinHttpOpenRequest(c, L"GET", L"/", NULL, NULL, NULL, WINHTTP_FLAG_SECURE);
    *http = *size = 0;
    if (!WinHttpSendRequest(r, NULL, 0, NULL, 0, 0, 0) || !WinHttpReceiveResponse(r, NULL)) err = GetLastError();
    else {
        WinHttpQueryHeaders(r, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, NULL, http, &len, NULL);
        while (WinHttpReadData(r, buf, sizeof(buf), &n) && n) *size += n;
    }
    WinHttpCloseHandle(r); WinHttpCloseHandle(c); WinHttpCloseHandle(s);
    /* Also what a handshake ends with when the server closes the connection or doesn't answer in time. */
    if (err == ERROR_WINHTTP_SECURE_CHANNEL_ERROR) printf("     winhttp   %ls: no handshake after %lu ms\n", host, GetTickCount() - start);
    return err;
}

static DWORD wininet_get(const WCHAR *host, DWORD *http, DWORD *size)
{
    HINET s = InternetOpenW(L"hydra-test", 1 /* DIRECT */, NULL, NULL, 0), r;
    WCHAR url[300]; char buf[8192]; DWORD err = 0, n, len = sizeof(*http);
    swprintf(url, 300, L"https://%ls:%d/", host, port);
    *http = *size = 0;
    r = InternetOpenUrlW(s, url, NULL, 0, 0x84000000 /* RELOAD | NO_CACHE_WRITE */, 0);
    if (!r) err = GetLastError();
    else {
        HttpQueryInfoW(r, 19 | 0x20000000 /* STATUS_CODE | FLAG_NUMBER */, http, &len, NULL);
        while (InternetReadFile(r, buf, sizeof(buf), &n) && n) *size += n;
        InternetCloseHandle(r);
    }
    InternetCloseHandle(s);
    return err;
}

static SOCKET dial(const WCHAR *host)
{
    ADDRINFOW hint = { .ai_socktype = SOCK_STREAM }, *ai, *p; SOCKET s = INVALID_SOCKET; WCHAR service[8];
    swprintf(service, 8, L"%d", port);
    if (GetAddrInfoW(host, service, &hint, &ai)) return s;
    for (p = ai; p; p = p->ai_next) {
        s = socket(p->ai_family, p->ai_socktype, p->ai_protocol);
        if (!connect(s, p->ai_addr, p->ai_addrlen)) break;
        closesocket(s); s = INVALID_SOCKET;
    }
    FreeAddrInfoW(ai);
    return s;
}

/* The handshake, then the certificate check that a careful program makes. Protocol 0
 * uses the newer SCH_CREDENTIALS and lets the system choose. */
static SECURITY_STATUS schannel_get(const WCHAR *host, DWORD protocol, DWORD *used, DWORD *policy, char *line, int line_size)
{
    static char in[65536]; int have = 0, n; SOCKET s = dial(host);
    SCHANNEL_CRED cred = { SCHANNEL_CRED_VERSION }; SCH_CREDENTIALS cred13 = { SCH_CREDENTIALS_VERSION }; CredHandle ch; CtxtHandle ctx; BOOL first = TRUE;
    DWORD flags = ISC_REQ_ALLOCATE_MEMORY | ISC_REQ_CONFIDENTIALITY | ISC_REQ_STREAM | ISC_REQ_REPLAY_DETECT | ISC_REQ_SEQUENCE_DETECT, attrs;
    SECURITY_STATUS st;

    *used = *policy = 0; line[0] = 0;
    if (s == INVALID_SOCKET) return HRESULT_FROM_WIN32(WSAGetLastError());
    cred.grbitEnabledProtocols = protocol;
    cred13.dwFlags = cred.dwFlags = SCH_CRED_NO_DEFAULT_CREDS | SCH_CRED_MANUAL_CRED_VALIDATION;
    if ((st = AcquireCredentialsHandleW(NULL, (WCHAR *)UNISP_NAME_W, SECPKG_CRED_OUTBOUND, NULL, protocol ? (void *)&cred : (void *)&cred13, NULL, NULL, &ch, NULL))) return st;
    for (;;) {
        SecBuffer ib[2] = { { have, SECBUFFER_TOKEN, in }, { 0, SECBUFFER_EMPTY, NULL } }, ob[1] = { { 0, SECBUFFER_TOKEN, NULL } };
        SecBufferDesc id = { SECBUFFER_VERSION, 2, ib }, od = { SECBUFFER_VERSION, 1, ob };
        st = InitializeSecurityContextW(&ch, first ? NULL : &ctx, (WCHAR *)host, flags, 0, 0, first ? NULL : &id, 0, first ? &ctx : NULL, &od, &attrs, NULL);
        if (st != SEC_E_INCOMPLETE_MESSAGE) {
            if (ob[0].cbBuffer) { send(s, ob[0].pvBuffer, ob[0].cbBuffer, 0); FreeContextBuffer(ob[0].pvBuffer); }
            if (!first && ib[1].BufferType == SECBUFFER_EXTRA) { memmove(in, in + have - ib[1].cbBuffer, ib[1].cbBuffer); have = ib[1].cbBuffer; }
            else have = 0;
        }
        first = FALSE;
        if (st == SEC_E_OK) break;
        if (st != SEC_I_CONTINUE_NEEDED && st != SEC_E_INCOMPLETE_MESSAGE) return st;
        if (have && st == SEC_I_CONTINUE_NEEDED) continue;
        if ((n = recv(s, in + have, sizeof(in) - have, 0)) <= 0) return SEC_E_INTERNAL_ERROR;
        have += n;
    }
    {
        const CERT_CONTEXT *cert; const CERT_CHAIN_CONTEXT *chain; SecPkgContext_ConnectionInfo info;
        CERT_CHAIN_PARA para = { sizeof(para) };
        SSL_EXTRA_CERT_CHAIN_POLICY_PARA ssl = { { sizeof(ssl) }, AUTHTYPE_SERVER, 0, (WCHAR *)host };
        CERT_CHAIN_POLICY_PARA pp = { sizeof(pp), 0, &ssl }; CERT_CHAIN_POLICY_STATUS ps = { sizeof(ps) };
        if (!QueryContextAttributesW(&ctx, SECPKG_ATTR_CONNECTION_INFO, &info)) *used = info.dwProtocol;
        if ((st = QueryContextAttributesW(&ctx, SECPKG_ATTR_REMOTE_CERT_CONTEXT, &cert))) return st;
        if (!CertGetCertificateChain(NULL, cert, NULL, cert->hCertStore, &para, 0, NULL, &chain)) return GetLastError();
        if (!CertVerifyCertificateChainPolicy(CERT_CHAIN_POLICY_SSL, chain, &pp, &ps)) return GetLastError();
        *policy = ps.dwError;
        CertFreeCertificateChain(chain); CertFreeCertificateContext(cert);
    }
    if (!*policy) {
        SecPkgContext_StreamSizes sz; static char msg[32768]; int len;
        QueryContextAttributesW(&ctx, SECPKG_ATTR_STREAM_SIZES, &sz);
        len = sprintf(msg + sz.cbHeader, "GET / HTTP/1.1\r\nHost: %ls\r\nConnection: close\r\n\r\n", host);
        SecBuffer b[4] = { { sz.cbHeader, SECBUFFER_STREAM_HEADER, msg }, { len, SECBUFFER_DATA, msg + sz.cbHeader },
                           { sz.cbTrailer, SECBUFFER_STREAM_TRAILER, msg + sz.cbHeader + len }, { 0, SECBUFFER_EMPTY, NULL } };
        SecBufferDesc d = { SECBUFFER_VERSION, 4, b };
        if ((st = EncryptMessage(&ctx, 0, &d, 0))) return st;
        send(s, msg, b[0].cbBuffer + b[1].cbBuffer + b[2].cbBuffer, 0);
        for (;;) {
            SecBuffer r[4] = { { have, SECBUFFER_DATA, in }, { 0, SECBUFFER_EMPTY }, { 0, SECBUFFER_EMPTY }, { 0, SECBUFFER_EMPTY } };
            SecBufferDesc rd = { SECBUFFER_VERSION, 4, r }; int i, extra = 0;
            st = have ? DecryptMessage(&ctx, &rd, 0, NULL) : SEC_E_INCOMPLETE_MESSAGE;
            if (st == SEC_E_INCOMPLETE_MESSAGE) {
                if ((n = recv(s, in + have, sizeof(in) - have, 0)) <= 0) return SEC_E_INTERNAL_ERROR;
                have += n; continue;
            }
            if (st != SEC_E_OK && st != SEC_I_RENEGOTIATE) return st; /* TLS 1.3 tickets come as RENEGOTIATE */
            for (i = 0; i < 4; i++) if (r[i].BufferType == SECBUFFER_DATA && r[i].cbBuffer) {
                snprintf(line, line_size, "%.*s", (int)min(r[i].cbBuffer, 15), (char *)r[i].pvBuffer);
                closesocket(s); DeleteSecurityContext(&ctx); FreeCredentialsHandle(&ch);
                return SEC_E_OK;
            }
            for (i = 0; i < 4; i++) if (r[i].BufferType == SECBUFFER_EXTRA) { extra = r[i].cbBuffer; memmove(in, r[i].pvBuffer, extra); }
            have = extra;
        }
    }
    closesocket(s); DeleteSecurityContext(&ctx); FreeCredentialsHandle(&ch);
    return SEC_E_OK;
}

static void good(const WCHAR *host)
{
    DWORD err, http, size, used, policy, protocols[] = { SP_PROT_TLS1_2_CLIENT, 0 }; SECURITY_STATUS st; char line[64]; int i;
    err = winhttp_get(host, &http, &size); REPORT(!err && http == 200 && size, "winhttp", host, "error %lu, HTTP %lu, %lu bytes", err, http, size);
    err = wininet_get(host, &http, &size); REPORT(!err && http == 200 && size, "wininet", host, "error %lu, HTTP %lu, %lu bytes", err, http, size);
    for (i = 0; i < 2; i++) {
        st = schannel_get(host, protocols[i], &used, &policy, line, sizeof(line));
        REPORT(!st && !policy && (protocols[i] ? used == protocols[i] : used >= SP_PROT_TLS1_2_CLIENT) && strstr(line, "200"), "schannel", host,
               "status %08lx, protocol %lx, certificate %08lx, \"%s\"", st, used, policy, line);
    }
}

static const CERT_CONTEXT *trust(HCERTSTORE store, const WCHAR *path)
{
    BYTE data[8192]; DWORD size = 0; const CERT_CONTEXT *cert = NULL;
    HANDLE file = CreateFileW(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    ReadFile(file, data, sizeof(data), &size, NULL); CloseHandle(file);
    CertAddEncodedCertificateToStore(store, X509_ASN_ENCODING, data, size, CERT_STORE_ADD_REPLACE_EXISTING, &cert);
    return cert;
}

int wmain(int argc, WCHAR **argv)
{
    static const WCHAR host[] = L"localhost";
    DWORD err, http, size, used, policy; SECURITY_STATUS st; char line[64]; WSADATA wsa; int i;
    WSAStartup(MAKEWORD(2, 2), &wsa);
    if (argc == 7) {
        HCERTSTORE root = CertOpenStore(CERT_STORE_PROV_SYSTEM_W, 0, 0, CERT_SYSTEM_STORE_CURRENT_USER, L"Root");
        const CERT_CONTEXT *ca;
        port = _wtoi(argv[2]);
        err = winhttp_get(host, &http, &size); REPORT(err == ERROR_WINHTTP_SECURE_FAILURE && !size, "winhttp", host, "refused before its CA is trusted: error %lu", err);
        ca = trust(root, argv[1]); REPORT(ca != NULL, "crypt32", host, "the CA is trusted now: error %lu", ca ? 0 : GetLastError());
        good(host);
        for (i = 0; i < 4; i++) {
            port = _wtoi(argv[3 + i]);
            err = winhttp_get(host, &http, &size);
            REPORT(err == ERROR_WINHTTP_SECURE_FAILURE && !size, "winhttp", host, "%s refused: error %lu", bad[i].what, err);
            err = wininet_get(host, &http, &size);
            REPORT(err == bad[i].wininet && !size, "wininet", host, "%s refused: error %lu, want %lu", bad[i].what, err, bad[i].wininet);
            st = schannel_get(host, SP_PROT_TLS1_2_CLIENT, &used, &policy, line, sizeof(line));
            REPORT(!st && policy == bad[i].policy && !line[0], "schannel", host, "%s refused: status %08lx, certificate %08lx", bad[i].what, st, policy);
        }
        if (ca) CertDeleteCertificateFromStore(ca);
        CertCloseStore(root, 0);
    } else for (i = 1; i < argc; i++) good(argv[i]);
    printf("%s: %d failures\n", failures ? "FAILED" : "PASSED", failures);
    return failures;
}
