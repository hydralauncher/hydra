# Steam for Windows games on a Mac: design

How a Windows game reaches Steam, what each way gives, and what its licence and Valve's terms allow.
Written 2026-12-25 from public documentation, sources that Valve publishes, and our own tests. Nothing from
NotProton (GPL-3.0) was read for it. This is an engineer's reading of licences, not legal advice.

**Decision.** Use Valve's own Windows client in the game's prefix (`steam.sh`). Do not build the bridge to the
Mac client until Valve allows it in writing: the code and headers it needs are not under an open source licence.

## How a game finds Steam

The game ships `steam_api[64].dll`. Its `SteamAPI_Init` needs [a running client, the same user, an App ID and a
licence for it](https://partner.steamgames.com/doc/api/steam_api). It reads the client's process id and the path of
`steamclient[64].dll` from `HKCU\Software\Valve\Steam\ActiveProcess`, loads that DLL, and the DLL talks to the
client through shared memory and events. In Wine these exist per prefix. Measured with the unmodified
`steam_api64.dll` of a game: `SteamAPI_IsSteamRunning` is 1 in the client's prefix and 0 in any other.

## The ways

| | A. Windows client in the prefix | B. Bridge to the Mac client |
| --- | --- | --- |
| What runs | Valve's unmodified client | our `steamclient[64].dll`, which calls Valve's `steamclient.dylib` |
| Sign-in | once more, shared by all prefixes | none, the Mac client has it |
| Disk and start | 1.8 GB once, about 11 s to the login window | a few MB, no wait |
| Achievements, stats, cloud API | Valve's own code | possible, each interface version needs a conversion |
| Multiplayer, lobbies, relay | Valve's own code | possible, callbacks and structures need a conversion |
| Overlay | Valve's Windows overlay hooks Direct3D in the game. Not tested with our renderers | the Mac overlay is made for games that the Mac client starts. No known way for a Wine process |
| Steam DRM wrapper | the client it looks for is there. Not tested | needs an imitation of the client's start handshake |
| VAC, other anti-cheat | not expected to work, not tested | the same |
| Two games at once | no, one prefix runs the client at a time | yes |
| Who maintains it | Valve | we do, for each SDK and client update |

A third way, one full client and login per prefix, costs 1.8 GB each and asks for a login each time. An
emulator or a replaced `steam_api.dll` is ruled out: it does not check that the player owns the game.

## Licences of the parts

Checked at [Proton `e78e1232`](https://github.com/ValveSoftware/Proton/tree/e78e12322b45bb31e95420a98d41e9aa13c2c07f).
Its `LICENSE` says that `LICENSE.proton` covers the "top level contents" and that other software is governed by the
licence "in each directory".

| Part | Licence | May we use it? |
| --- | --- | --- |
| Top level scripts (`LICENSE.proton`) | BSD 3-clause | yes, with the notice |
| `steam_helper/steam.c` | BSD 3-clause, in the file | yes, but it is made to load `lsteamclient` |
| `lsteamclient/` | [`lsteamclient/LICENSE`](https://github.com/ValveSoftware/Proton/blob/e78e12322b45bb31e95420a98d41e9aa13c2c07f/lsteamclient/LICENSE) is the **Steamworks SDK licence**. `steamclient_main.c` has no notice of its own | not without Valve's consent |
| `lsteamclient/steamworks_sdk_*/` (headers) | Steamworks SDK licence | not to publish. It grants use "solely to develop the Licensee Software", a program that uses Steamworks |
| `steamclient.dylib`, `steamclient64.dll` | Steam Subscriber Agreement, part of the client | use the installed copy, never ship it |
| Wine | LGPL-2.1 | as today |

Clauses of the SDK licence that matter:

- 1.1(b): only the `redistributable_bin` folder may be distributed.
- 2.4: no "software to replace the SDK's functionality", and programs talk to Steam "always through the application
  programming interface (API) provided by the SDK Redistributables". A DLL that stands in for `steamclient64.dll`
  is hard to fit into that.
- Valve also says the SDK is [incompatible with copyleft licences](https://partner.steamgames.com/doc/sdk/uploading/distributing_opensource).

Writing the interface tables again from the public reference avoids copying, but anyone who downloaded the SDK has
accepted 2.4, and the reference does not give the old versions or the memory layout.

## Valve's terms

[Steam Subscriber Agreement](https://store.steampowered.com/subscriber_agreement/), revised September 10, 2026:

- 2.G forbids to "reverse engineer [...] modify, disassemble, decompile, create derivative works" of the client, and
  to "emulate or redirect the communication protocols used by Valve in any network feature".
- 4.B: "you will not tamper with the execution of Steam", and no "unauthorized third-party software [...] in
  interacting with or controlling the processes or user interface of Steam".
- 9.C and 4.D let Valve restrict or end an account.

Way A runs the unmodified client as Windows would; the agreement does not mention compatibility layers. Risk: low, not
none. We must not automate the login, read its tokens, or change its files. Way B loads the client's private library
into a program Valve does not know, through interfaces it does not document. Valve does the same for Proton, but it is
Valve. Risk to the player's account and to Hydra: real, and theirs to accept, not ours. Ask Valve first.

## Way A in detail

`steam.sh` implements it. One prefix, `steam-client/prefix`, holds the installed and signed-in client. Each game
prefix gets links to its `Program Files (x86)/Steam`, `Common Files/Steam` and `AppData/Local/Steam`, and a copy of its
registry keys and `MachineGuid`, so that Steam sees one computer. The client then runs inside the game's prefix. A lock
stops a second prefix from starting it: two clients on the same files would damage them.

This keeps one prefix per game, one login and one copy on disk. Running every Steam game in one shared prefix would
also work, and is what Windows does, but games would share DLL overrides, registry and renderer settings.

Wine protects saved secrets with a key that is public, so whoever can read the folder can use the login. It has mode
0700. Do not put it in a backup or a bug report.

## Way B, if Valve agrees

1. `steamclient.dll` and `steamclient64.dll` of ours, builtin Wine DLLs with a Unix half, at the paths that
   `ActiveProcess` names. The game and its `steam_api` DLL stay as they are.
2. The Unix half opens `steamclient.dylib` of the installed Mac client. This is feasible: in Valve's
   [public package](https://client-update.steamstatic.com/steam_client_osx) 1797911173 it has an arm64 half, and our
   loader has the entitlement to load a library of another team.
3. Each interface version is a table of functions in Microsoft's C++ calling convention, in ARM64EC and i386, that calls
   the Mac table. Structures differ: Steam packs them to 4 bytes on macOS and Linux and to 8 on Windows. Strings with
   paths need a conversion.
4. Callbacks are polled with `Steam_BGetCallback` and converted by number. Unknown numbers are dropped and logged.
5. A small `steam.exe` keeps the process that `ActiveProcess` names alive.

Valve's published `lsteamclient` does not run on the Mac client as it is. It refuses to start without
`Steam_IsKnownInterface` and `Steam_NotifyMissingInterface`, and the dylib exports neither.

Not known, and only a test with a signed-in Mac client can tell: whether it accepts the App ID of a game without a Mac
version, counts its playtime, and unlocks its achievements. That test needs the user's consent, since it uses their
account. No prototype was written: every useful one starts with the headers above.
