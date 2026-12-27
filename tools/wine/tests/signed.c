/* Does WinVerifyTrust accept this file? Prints the answer, and exits with 0 for yes and 1 for no.
 * What Windows says: 800b0100 no signature, 80096010 changed after signing, 800b0109 a root that nobody trusts,
 * 800b010a an issuer that nobody knows. */

#include <windows.h>
#include <wintrust.h>
#include <softpub.h>
#include <stdio.h>

int wmain(int argc, WCHAR **argv)
{
    GUID action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    WINTRUST_FILE_INFO file = { sizeof(file), argv[1] };
    WINTRUST_DATA data = { sizeof(data) };
    LONG answer;

    data.dwUIChoice = WTD_UI_NONE;
    data.fdwRevocationChecks = WTD_REVOKE_NONE;
    data.dwUnionChoice = WTD_CHOICE_FILE;
    data.pFile = &file;
    data.dwStateAction = WTD_STATEACTION_VERIFY;
    answer = WinVerifyTrust(INVALID_HANDLE_VALUE, &action, &data);
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    WinVerifyTrust(INVALID_HANDLE_VALUE, &action, &data);
    printf("%08lx\n", answer);
    return answer != 0;
}
