# Wine for Apple silicon

Scripts that build an arm64 Wine for macOS. x86 code in Windows programs is translated by
[FEX](https://github.com/FEX-Emu/FEX): x86_64 through ARM64EC, i386 through WoW64. Nothing in
it is an x86 Mach-O, so nothing in it needs Rosetta.

Sources and build output stay out of the repository. The defaults assume this layout:

| Path | Contents |
| --- | --- |
| `<parent>/runtime/tools/wine` | this folder |
| `<parent>/toolchain/llvm-mingw` | [llvm-mingw](https://github.com/mstorsjo/llvm-mingw) with the arm64ec, aarch64, x86_64 and i686 targets |
| `<parent>/build/runtime` | downloads, source trees, objects, logs, test prefixes |
| `<parent>/out/wine-arm64` | the finished runtime, with a `BUILDINFO` |

`HYDRA_WINE_BUILD`, `HYDRA_WINE_OUT`, `LLVM_MINGW` and `JOBS` (default 6) override them.

## Build

Needs Xcode with the macOS 27 SDK, and `brew install bison flex cmake ninja meson pkgconf`.

```sh
./fetch.sh        # download, check SHA-256, apply patches
./build-wine.sh   # builds FreeType, GnuTLS, libusb and GStreamer first if they are missing
./build-fex.sh
./build-vulkan-loader.sh   # the Khronos loader as vulkan-1.dll
./assemble.sh     # strip, sign, write BUILDINFO, switch out/wine-arm64 in one rename
./test.sh         # or one step, such as: ./test.sh prefix i386
./test-apps.sh    # downloads and runs 21 real programs, or those named; see the head of the file
```

`sources.tsv` pins every source, and llvm-mingw, by version and hash. A build script re-fetches a source when its
pin or patches change. To change a patch, commit in `build/runtime/src/<name>` and run
`./export-patches.sh <name>`.

`test.sh` opens a small window for a few seconds. From a shell without a graphics session (ssh, an
agent) it has LaunchServices start it again in the logged-in user's session.

`tests/displaymode.c` changes the display mode as games do, and `tests/display-mode.m` prints what macOS shows meanwhile
and which process is in front. They change the real screen and need a Mac that nobody uses, so no step runs them.

## Signing and 32-bit programs

Apple's restricted entitlement `com.apple.developer.cross-architecture-support` gives a process 4K
pages and memory below 4GB, which 32-bit programs need. macOS kills a binary that carries it without
a matching provisioning profile, so there are two kinds of build:

| | ad hoc (default) | with a profile |
| --- | --- | --- |
| aarch64 and x86_64 programs | yes | yes |
| i386 programs | no, and Wine says why | yes |
| Page size | 16K, 4K protection emulated by Wine | 4K |

```sh
HYDRA_WINE_PROFILE=/path/to/wine.provisionprofile HYDRA_WINE_IDENTITY="Developer ID Application: ..." ./assemble.sh
```

A prefix made by an ad hoc build has no 32-bit half. A signed build that was assembled later adds it at the
first start.

To get the profile, in Certificates, Identifiers & Profiles, as Account Holder or Admin:

1. [Register an App ID](https://developer.apple.com/help/account/identifiers/register-an-app-id/):
   Identifiers, +, App IDs, App, an explicit bundle ID, and the capability "Cross-architecture
   Compatibility Framework".
2. [Create a Developer ID Application certificate](https://developer.apple.com/help/account/certificates/create-developer-id-certificates/),
   if there is none.
3. Profiles, +, Developer ID, then that App ID and certificate. Apple has no help page for this kind of
   profile; the steps are those of the
   [App Store one](https://developer.apple.com/help/account/provisioning-profiles/create-an-app-store-provisioning-profile/).

The capability needs no request to Apple and allows Developer ID, so distribution outside of the App
Store: Xcode's `DVTPortalCachedPortalCapabilities.json` says so (`distributionApprovalRequired: false`).
Apple's public list of macOS capabilities does not have it.

## x86 correctness and speed

The defaults are what x86 guarantees. A launcher can trade one for speed in a single game:

| Guarantee | Variable that drops it | Cost of keeping it, on an M4 Pro |
| --- | --- | --- |
| Code that is overwritten without a flush runs as written | `FEX_SMCCHECKS=none` | 20 us for each time code is patched and run |
| Locked updates across a cache line are atomic | `FEX_STRICTINPROCESSSPLITLOCKS=0` | 6 us for each such update |
| SSE: sign of a new NaN, `DAZ`, and `FTZ` on results only | `FEX_HOSTFEATURES=disableafp` | 22 to 25 ns for a call to a Wine DLL from x64 code that computes with floats |

x86_64 code runs `GetCurrentThreadId`, `TlsGetValue` and `QueryPerformanceCounter` without a call into Wine.
So does it with critical sections that no other thread holds or waits for. `FEX_INLINENATIVEFUNCTIONS=0` calls Wine again,
should a game have trouble with that. `FEX_CALLRETURNSTUBS=0` turns off faster returns in code that Mono generates.
When Mono gives a call its final target, the translations around it follow in place. `FEX_MONOCALLREPATCH=0` translates them again.
`FEX_TSOINUNIXCALLS=1` makes calls into the unix side of Wine faster; it is off until games have been measured with it.

x87 code computes with doubles where that gives the same bits as 80-bit floats: with results rounded to 53 bits, as
Windows programs start, or to 24 bits, as Direct3D 9 sets it. `FEX_X87DOUBLES=0` uses the 80-bit routines for everything.
Results with 64 bits take a short routine of our own. The tests `x87exact`, for single operations, and `x87fuzz`, for random
programs, compare the two bit for bit; the random programs also save and restore the state, use MMX and transcendental
functions, and run while exception handlers and other threads read and change their registers. Two things differ from a processor. The x87 now raises "inexact", "overflow" and
"underflow" in MXCSR, which belongs to SSE. And a signalling NaN that is loaded and stored right away in the same format stays
one, with or without the fast path; that shortcut is FEX's.

The transcendental instructions, such as `fsin`, compute with 128-bit integers and a known error bound, and only where the
rounded result is certain. For the rest, less than one argument in a hundred, they use the 128-bit floats of FEX. `test-x87.sh` compares
the two, natively and without Wine, bit for bit and flag for flag, and checks that it would find a wrong last bit.

Threads signal and wait for semaphores and events through memory that wineserver shares with the process that made
them. `WINE_FAST_SYNC=0` sends everything to wineserver again, should a game have trouble with that.
`sync.sh 200` repeats the test of it on all architectures, also with garbage in that memory.

32-bit programs get 4 GB of address space, also those that don't ask for it, as on Proton. `WINE_LARGE_ADDRESS_AWARE=0`
leaves them 2 GB, should a game take a high address for a negative number. `WINE_SIMULATE_WRITECOPY=1` shows a program pages of
its image as copied after it changed their protection; the launchers of Battle.net and Ubisoft always see that.
Of the launchers, only what `tests/launchers.c` and `tests/writecopy.c` check has been tested, not the launchers themselves.

A quotient that does not fit raises an exception, and SSE sets its exception flags, at no measurable cost.
`tests/x86.c` checks all of this, and `x86-x86_64.exe bench` times it.

`profile/hot-code.py <wine> <prefix> <Program.exe>` shows what a running program spends its time on: modules, Mono methods,
our DLLs and macOS. With `--read-only` it loads nothing into the program.

## Media

Wine plays films and compressed sound through GStreamer. `build-gstreamer.sh` links GStreamer, the plugins Wine uses,
GLib and FFmpeg into one library, `lib/external/libgstmedia.1.dylib`, so there is no plugin folder and no registry file.

| Decoded by | Formats |
| --- | --- |
| macOS (VideoToolbox, AudioToolbox) | H.264, AAC, MPEG audio |
| FFmpeg, in the library | MPEG-1 and MPEG-2, WMV 7 to 9 and VC-1, WMA, MPEG-4 part 2, Cinepak, Indeo, MJPEG, ADPCM |
| Wine itself (mpg123) | MP3 through ACM and the MP3 DMO |

The library has no decoder for H.264, HEVC or AAC, and the build stops if one gets in. Patents may cover WMV 9, VC-1 and
WMA; `HYDRA_WINE_MEDIA_WINDOWS_CODECS=0 ./build-gstreamer.sh` leaves those decoders out.

To use a changed library, as the LGPL allows, edit the sources, run `build-gstreamer.sh`, sign the result ad hoc
(`codesign -s - -f`) and put it in the place of `lib/external/libgstmedia.1.dylib`. The loader has the entitlement to
load it whoever signed it.

`test-media.sh` makes its own films and sounds and decodes them through DirectShow, the Windows Media reader, Media
Foundation, ACM and XAudio2. It also plays damaged films, stops films early and at their end, and counts every GStreamer
critical message as a failure.

Not covered: HEVC, protected (DRM) files, and Media Foundation programs that ask for WMV as RGB without the converter
(`MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING`). WMV 9, VC-1 and WMA Pro have a decoder but no test.

## Prefixes

A prefix holds copies of Wine's DLLs, FEX included. The first program after an update of the runtime
renews them, because `assemble.sh` gives `wine.inf` a new time.

Do not disable `mscoree` for programs: .NET needs it to load. `WINEDLLOVERRIDES=mshtml=` is enough.

## Steam

`steam.sh` installs Valve's own Windows client once and lets the prefix of each game use it, with one login. Programs
find Steam only inside their own prefix, so the client runs there, from links to the shared copy.

```sh
./steam.sh install                 # 1.8 GB, no window
./steam.sh login                   # opens Steam: its user signs in, then quits it
./steam.sh stop                    # ends a session of login that was left behind
./steam.sh start <prefix>          # before the game; ends when Steam is signed in
SteamAppId=<id> SteamGameId=<id> WINEPREFIX=<prefix> wine game.exe
./steam.sh stop <prefix>
```

Games in Valve's own wrapper don't start this way: they end with "Application load error". Steam has to start them,
and for that they must be in its library. `steam-play.sh` puts a link to a folder of ours there for as long as the game
runs. The renderers that `with-renderer.sh` chooses reach the game and not Steam.

```sh
./with-renderer.sh dxvk,vkd3d-proton ./steam-play.sh start <prefix> <folder of the game> [arguments]
./steam-play.sh stop <prefix>     # the game first, then Steam: some games fail when Steam goes before them
./steam-play.sh saves <app id>    # what Steam's log says about the saves of this game
```

A start by Steam is also a sync of the saves, down before the game and up after it, if the user has Steam Cloud on.
So `start` refuses when it finds files that could be saves, in the prefix, in the folder of the game or in what Steam
keeps for it, and when `Documents` of the prefix is a link to the Mac's own. `HYDRA_STEAM_SAVES=sync` says that the
user agrees. The check is a guess: only the maker of a game knows its places.

Steam's record of a game's saves, `remotecache.vdf`, lies in the folder that all prefixes share. In a prefix without the
files Steam can take them for deleted, and delete them in the cloud. So before every start `steam-cloud.pl` leaves only
records there that are true in this prefix. It keeps the others per prefix, or sets them aside in `steam-client/cloud`, and
deletes none. Hydra's app has the same rule and uses the same folders. If a step of it fails, Steam does not start.

After a crash or a power cut the link stays in the library until the next `start`, `stop` or `tidy`. `steam.sh` does not
look for it, so run `./steam-play.sh tidy` before `steam.sh start` and `steam.sh login`.

Steam sometimes forgets the game after its user has accepted a licence. 15 s after the last window of the licence is gone
`start` asks for the game once more, and never while one is open. If that doesn't help, or if no window of a licence was
found for 300 s, it prints "Accept the licence terms in Steam, then press Play again", ends Steam and returns 3. It never
answers for the user. `steam-windows.js` counts windows by owner and number, which needs no permission of macOS.

Only a stand-in for Steam has tested the script so far (`test.sh steamplay`).

It needs a signed build, since the installer and Steam's service are 32-bit programs. The client itself is x86_64.
Only one prefix can run it at a time. The folder `steam-client` holds the login, and Wine does not protect it: keep it
private. A bridge to the Mac client, licences and Valve's terms are in [STEAM-BRIDGE.md](STEAM-BRIDGE.md).

## Renderers

`tools/wine/renderers` builds the Direct3D implementations into `<parent>/out/renderers/<name>`,
each with a `renderer.json`. A launcher picks them for each game with environment variables, so there
is one copy of Wine and nothing is copied to the prefix:

1. Take the chosen renderers in order, then everything in their `needs`, recursively. Direct3D 10, 11
   and 12 must come from one choice, because they share `dxgi.dll`. Direct3D 9 is independent.
2. `WINEDLLPATH_PREPEND` is their `lib/wine` folders, joined with `:`. Wine searches these before its
   own, also for DLLs that no prefix has, such as `winemetal.dll`.
3. Set every variable in each `env`.
4. If one has `vulkan`, set `VK_DRIVER_FILES` to that file.

`with-renderer.sh` does this and is the reference:

```sh
./with-renderer.sh mtld3d,dxmt "$PWD/../../../out/wine-arm64/bin/wine" game.exe
```

`WINEDLLPATH_PREPEND_APPS` does the same for single programs, so that a launcher and its game can use different
renderers in one prefix: `"game.exe=dir:dir;/path/of/a/game=dir"`. A name stands for programs of that name, a path for
all programs below it. The first match counts and takes the place of `WINEDLLPATH_PREPEND`. The choice is for a whole
process, never for one DLL. Programs that are started later inherit both variables.

`vulkan-1.dll` is the Khronos loader. Unlike Wine's it supports layers, which overlays and some launchers need.
`WINEDLLPATH_PREPEND=<runtime>/lib/vulkan-1-wine` brings Wine's back.

`WINEDLLPATH_PREPEND` is ours. Upstream's `WINEDLLPATH` comes after Wine's own folder and cannot
replace a DLL. Set the variables for `wineserver`'s first process too: a running program keeps the
renderer it started with.

Without any of this, Vulkan programs use the Vulkan loader and KosmicKrisp inside the runtime.
`VK_DRIVER_FILES` or `VK_ICD_FILENAMES` replaces the driver.

## Logs and measurements

| Setting | Effect |
| --- | --- |
| `WINEDEBUG=+timestamp,+pid,err+all,fixme-all,+report` | Few lines, enough for a report: programs that start and end, exit codes, libraries that could not be loaded, errors, and crashes with module and offset. Don't share `+process`: it has command lines, which can hold sign-in data. |
| `HYDRA_EXIT_LOG=/folder` | wineserver writes `exit-<pid>.json` for each process that ends: `code` as Windows sees it, and `how`: `exit`, `exception`, or `terminated` by another. Set it before the first program of a prefix starts. |
| `HYDRA_FRAME_LOG=/folder` | Loads `libhydraframes.dylib`, which records how fast programs draw. |

A program can print anything. Only share lines in the format of Wine.

## Switches

| Setting | Turns off |
| --- | --- |
| `WINE_IMAGE_CACHE=0` | The shared copies of large libraries in `<prefix>/image-cache` |
| `WINE_WATCH_DIRECTORIES=0` | Telling programs about changed files (`ReadDirectoryChangesW`). For wineserver: set it before the first program of a prefix starts. |
| `HKCU\Software\Wine\Mac Driver`, `RawMotionFromEvents`=`n` | Raw mouse motion from events that the Game Controller framework doesn't report |

## Launchers

`launchers.json` says for the launchers of EA, Epic and Ubisoft which renderer they get, whether they need .NET, and why.
`with-launcher.sh` applies it and is the reference. Use it for the installer already:

```sh
WINEPREFIX=... ./with-launcher.sh ea "$PWD/../../../out/wine-arm64/bin/wine" EAappInstaller.exe /quiet
```

.NET is Wine Mono, from the package that `sources.tsv` pins. It is not part of the runtime, and only prefixes that need it
get it: the package is 83 MB, 225 MB when installed, which takes 3 to 4 seconds.

## Status

Measured on an M4 Pro with macOS 27.3, Wine 12.0-rc3 and FEX-2612.1:

| Step of `test.sh` | Ad hoc | With a profile |
| --- | --- | --- |
| `prefix`: a prefix is made, with its 32-bit half if there is a profile | passes | passes |
| `boot`: a start logs no error and the services run | passes | passes |
| `aarch64`, `x86_64`: console program | passes | passes |
| `x86`, `x87`: what x86 guarantees | passes | passes |
| `i386`: console program | fails, needs the entitlement | passes |
| `window`: macOS lists the program's window | passes | passes, also i386 |
| `tls`: WinHTTP, WinINet and Schannel, and bad certificates are refused | passes | passes |
| `dsound`: DirectSound from several threads, sounds made out of earshot, and formats that make no sense | not run | passes, also i386 |
| `races`: reads, bad pointers, thread pools and atomics while other threads interfere | not run | passes, also i386 |
| `vulkan`: loader and KosmicKrisp | passes | passes |
| `pictures`: every renderer draws the picture that it should, read back by the program | not run | passes, also i386 |
| `renderers`: every renderer draws to a window | passes | runs to the end, also i386 |
| `rosetta`: every Mach-O is arm64, no process is translated | passes | passes |

The console program checks the architecture it sees, 4K page protection, self-modifying code,
floating point, files and mappings, 16 threads on contended atomics, x86 memory ordering, 20000
structured exceptions, exact state at a divide by zero, and the handler of a stack overflow.

`test-apps.sh` runs real programs: 7-Zip and its MSI, zstd, Notepad++ and its NSIS installer, PowerShell on .NET 11 and
on .NET 6, Godot on Vulkan, LÖVE on OpenGL, Node.js, Python, Git with its Unix shell, Java, Chromium, Electron, Hugo,
ripgrep, and NuGet on Mono. Those with a window need one; the rest runs without. Many are run in 64 and in 32 bits.

### Known failures

- The `_console.exe` of Godot, which starts the real program and waits for it, does not end.
- Built without OpenGL.
- There is no 64-bit `d3d8.dll`. Wine builds it for i386 only, with the other DLLs of that kind.
- Without the entitlement a program that itself reads the clock page at `0x7ffe0000` takes 2 us for each
  read. `GetTickCount` and the other functions of Windows are not affected.
- `test.sh renderers` cannot look at the layers of a build with a profile, because the hardened runtime does
  not load its library. `pictures` checks what they draw, but not what reaches the screen.
- The deployment target is 26.4, the first system with the x18 call Wine needs, but nothing was run
  on macOS 26. Upstream asks for macOS 27 on arm64.
- Wine's PGP signature is not checked, only the pinned hash.
- `WinVerifyTrust` accepts a program that anybody signed, with a certificate of his own or of an issuer nobody knows.
  It notices a missing signature and a changed file. For certificates that are signed with SHA-256, so all of today,
  `wintrust` asks for a hash with room for 20 bytes, takes the error for the end of the check, and reports success.
  Without that, unknown issuers would still pass, because `crypt32` ignores partial chains. Both are upstream's.
  athei's commits `08d9534` to `50f97da` are the way to refuse them. That needs the older roots that Windows trusts
  and macOS doesn't. `test.sh signed` shows it.
- A thread that is killed while it frees memory can crash its process, which was about to end: `quit_handler` calls
  `pthread_exit` inside the allocator's lock. Seen once, in `NtReadFile`.
- A crash inside the translator while it holds the lock of its code can leave the x86-64 program standing still for good:
  handling the crash translates code, which needs that lock. It should end with an entry in the log instead.
- An x86-64 program that calls address 0 ends at once with code 5, and its own crash handler doesn't run. An empty entry
  of FEX's lookup cache looks like one for address 0, so the thread really jumps there. The log then says "Exception frame
  is not in stack limits". Calls of address 0 from ARM64EC, ARM64 and x86 code reach the handler.
- A program that only waits for short times can outlive its wineserver when that dies, since such waits don't reach it.
  Seen once.
- `ReadFile` straight into memory that holds code which has already run fails with `ERROR_NOACCESS` (998) in x86 and
  x86-64 programs. FEX protects such pages to notice changes. It can lift that for a read, and does so for Persona 5
  Royal only.
- A film or a game that waits for its sound can stand still when macOS starts a sound output and then never asks it for
  sound. Seen with the built-in speakers while the Mac was locked, its lid closed and the display off; with the lid
  closed alone they work. `winecoreaudio.drv` moves a stream on only in
  `ca_render_cb`. Planned after 0.0.1: when a playing stream has had no call for half a second, its timer thread
  (`unix_timer_loop`) consumes the frames by the system clock and drops them, until calls come again, and none are
  counted twice. The test needs a switch that holds the calls back, for 64 and 32 bits: a film must end on time without
  them, with calls that stop in the middle, and with calls that return.
- A program that takes seconds until macOS has launched it comes to the front then, even if its user has gone to another
  program meanwhile. `winemac.drv` asks for that once, at the launch. But macOS also does it unasked: with a delay made on
  purpose the program came forward in 3 of 3 tries without a request.
- `winemac.drv` moves a full-screen window that is smaller than the display 30 points down, below the menu bar. Windows leaves
  it at 0,0. It happens when a game goes back to a larger mode and keeps its small window, and the window stays there.
- With `EmulateModeset` Wine offers a different list of display modes. A game that saves its resolution as a number in that
  list can come up with a wrong one after the setting was switched on or off, until the resolution is chosen again in the
  game.
- Fallout: New Vegas and its launcher each log one failed allocation of about 2 GB. Both go on without it.
- Fallout: New Vegas came up once without a window: it ran, but its window was 1x1. Five later starts were fine, and the
  logs don't show a cause.

## Licenses and credit

- Wine is LGPL-2.1-or-later, and so is every patch in `patches/wine`, ours included. Whoever ships
  the binaries must offer the matching source: `sources.tsv` plus `patches/`.
- `patches/wine/0001` to `0023` are by Alexander Theißen
  ([Mach9](https://github.com/athei/mach9)), some of them based on
  [Hadron](https://github.com/Broyojo/hadron), taken from
  [wine-macos-arm64](https://github.com/iagodpassos/wine-macos-arm64) (LGPL-2.1).
- `patches/wine/0024` to `0049` and `0063` onwards are ours, except those named here. Most of `0029` is from
  CodeWeavers' published
  [CrossOver 26.2.0 source](https://media.codeweavers.com/pub/crossover/source/crossover-sources-26.2.0.tar.gz)
  (`dlls/winemac.drv/d3dmetal.c` and `d3dmetal_objc.m`, by Brendan Shanks, LGPL-2.1-or-later).
- `patches/wine/0050` to `0062` come from others or are based on their work, as each patch says: `0050`, `0057`, `0058` and
  `0062` from Valve's Wine (LGPL-2.1), by Steven Noonan and Paul Gofman; `0051` to `0056` from
  [proton-ge-custom](https://github.com/GloriousEggroll/proton-ge-custom), by Sebastian Matkovich, Jason Eggleston,
  GloriousEggroll, giantorth and Grigory Romodanovskiy, and `0069` by GloriousEggroll; `0059` to `0061`, `0080`,
  `0082` and `0083` are based on CodeWeavers' published CrossOver 26.3 source (LGPL-2.1-or-later). That the EA app needs
  `0081` is known from Proton-GE's settings; its code is ours.
- FEX is MIT. `patches/fex/0001` to `0004` are by Alexander Theißen, from
  [athei/FEX](https://github.com/athei/FEX) (MIT); `0005` onwards are ours, also MIT. `0011` undoes the
  default that `0003` sets.
- FreeType is used under the FreeType License.
- The Vulkan loader for macOS is Apache-2.0 and KosmicKrisp (Mesa) MIT; both are built by `tools/wine/renderers`.
  `vulkan-1.dll` is the same Khronos loader (Apache-2.0), built by `build-vulkan-loader.sh`, without changes.
- Each folder in `patches/` holds the license text of its source. The scripts here are under Hydra's own license.
- GStreamer, its plugins, GLib, proxy-libintl and FFmpeg are LGPL, built without their GPL parts; PCRE2 is BSD.
  `patches/gst-plugins-good` and
  `patches/gst-plugins-bad` are ours, under the LGPL of those sources.
- GnuTLS, libtasn1 and libusb are LGPL-2.1-or-later. GMP and Nettle are LGPL-3.0-or-later or
  GPL-2.0-or-later, at your choice.
- Wine Mono is not in the runtime but a package of its own, which we don't change. By its `COPYING` it is MIT and LGPL,
  with FNA under Ms-PL and MIT, and FAudio, FNA3D, MojoShader and SDL under zlib; `ICSharpCode.SharpZipLib` is GPL with an
  exception for linking. Whoever ships the package must offer its source, `wine-mono-11.3.0-src.tar.xz` from the same address.
- Nothing comes from NotProton, MetalSharp-Wine, the CrossOver app or Apple's Game Porting Toolkit.

`keep-symbols.sh` keeps the unstripped files of a build beside it, for profiles and crash reports. Run it before the next build.

`assemble.sh` copies the license texts to `share/licenses` in the runtime.

### Origin of the borrowed patches

Every one in the tables is by Alexander Theißen. "Unchanged" means that `git patch-id` is the same as upstream's.

| patches/wine | Commit (LGPL-2.1-or-later) | | Lines |
| --- | --- | --- | --- |
| 0001 | [`1e60de29e4ef`](https://github.com/athei/wine/commit/1e60de29e4efc99d7f486fd21049d78941ab8c16) | unchanged | +119 -3 |
| 0002 | [`f589279493c8`](https://github.com/athei/wine/commit/f589279493c8da2f2085711b59adf575364d90ba) | unchanged | +24 -1 |
| 0003 | [`563e60f7f10f`](https://github.com/athei/wine/commit/563e60f7f10fbe5903c44e28e44ea92056cc1367) | adapted to this Wine version | +974 -47 |
| 0004 | [`cabb5903c941`](https://github.com/athei/wine/commit/cabb5903c941c73db563d0b02d0b05b0ffff8395) | unchanged | +2 -1 |
| 0005 | [`893463f7747a`](https://github.com/athei/wine/commit/893463f7747a7c302ef05b46aafaf5e5e269c228) | unchanged | +7 -5 |
| 0006 | [`d45075096a50`](https://github.com/athei/wine/commit/d45075096a509e3c9b75f872d6695e4a7d367cc8) | unchanged | +8 -0 |
| 0007 | [`8498bb229e91`](https://github.com/athei/wine/commit/8498bb229e91481b1614bac8cec7b3f408fa5834) | unchanged | +17 -4 |
| 0008 | [`61ab32c3d239`](https://github.com/athei/wine/commit/61ab32c3d2393850b369b395a0a3d04f448f4245) | unchanged | +2 -1 |
| 0009 | [`987cb80f2664`](https://github.com/athei/wine/commit/987cb80f2664ac84199da7ea1c20f66c20027e3e) | unchanged | +13 -10 |
| 0010 | [`077f5e1c1f49`](https://github.com/athei/wine/commit/077f5e1c1f49720976db72826f1f61b3fa0d51ce) | unchanged | +12 -0 |
| 0011 | [`b07f1e088cf4`](https://github.com/athei/wine/commit/b07f1e088cf4dfaf28d2ae0591e06b695a35c8b4) | adapted to this Wine version | +32 -0 |
| 0012 | [`885f98018e8b`](https://github.com/athei/wine/commit/885f98018e8b6ae7b6eb4fa9b15ece598905ca2b) | unchanged | +7 -7 |
| 0013 | [`8f50e303d28d`](https://github.com/athei/wine/commit/8f50e303d28d103d272ed63974ed7e0c91a2b5d7) | adapted to this Wine version | +14 -1 |
| 0014 | [`e96994b5b1b5`](https://github.com/athei/wine/commit/e96994b5b1b5d8450e75a411442b4147f1d32536) | unchanged | +102 -7 |
| 0015 | [`4530997cf017`](https://github.com/athei/wine/commit/4530997cf01797c484ddf44a4d46553027665854) | adapted to this Wine version | +429 -31 |
| 0016 | [`f7c3d8c6cf3a`](https://github.com/athei/wine/commit/f7c3d8c6cf3a339b5d6d16dfeb3395b65b070bca) | unchanged | +8 -0 |
| 0017 | [`01b87f634899`](https://github.com/athei/wine/commit/01b87f6348996ed16c6432681fb870624df3117a) | unchanged | +26 -1 |
| 0018 | [`9dc0e1b92469`](https://github.com/athei/wine/commit/9dc0e1b92469934167dd359c41cdb6570f8158f8) | unchanged | +13 -0 |
| 0019 | [`b61e8da70a2e`](https://github.com/athei/wine/commit/b61e8da70a2ed8f4375d9b6d8b43e612d4bc9c59) | adapted to this Wine version | +67 -13 |
| 0020 | [`8727cb9c4691`](https://github.com/athei/wine/commit/8727cb9c4691a6d1a15cbbd4e9331d822efcaf87) | unchanged | +142 -0 |
| 0021 | [`4d8fc6bad30b`](https://github.com/athei/wine/commit/4d8fc6bad30b0dddaf9fca2b2274937406d859c1) | unchanged | +61 -12 |
| 0022 | [`6ee75a34b22f`](https://github.com/athei/wine/commit/6ee75a34b22fab5d02c4061c0f283372713d0690) | unchanged | +68 -14 |
| 0023 | [`b86b86b67f31`](https://github.com/athei/wine/commit/b86b86b67f31bdc311d25a5ae8f2d36250fd67d1) | unchanged | +3 -1 |
| 0107 | [`2a0aa208f080`](https://github.com/athei/wine/commit/2a0aa208f080f668999ef713846afad84c99a4e5) | unchanged | +96 -39 |
| 0108 | [`a9210372248d`](https://github.com/athei/wine/commit/a9210372248dfa99a14827a60235223632ef4fd8) | adapted to this Wine version | +10 -2 |
| 0109 | [`40c00b664ac7`](https://github.com/athei/wine/commit/40c00b664ac7d60d5747861b1da293c09708e6fc) | unchanged | +109 -61 |
| 0110 | [`ce2bd997c420`](https://github.com/athei/wine/commit/ce2bd997c420343cc7eb293f39e82a4e50334a46) | unchanged | +4 -1 |

| patches/fex | Commit (MIT) | | Lines |
| --- | --- | --- | --- |
| 0001 | [`194c0384c192`](https://github.com/athei/FEX/commit/194c0384c1925968b78aab3945e4dbc3ce14eb9c) | unchanged | +433 -79 |
| 0002 | [`485fb686f6e4`](https://github.com/athei/FEX/commit/485fb686f6e4e70276ffa7e29456e62055962f47) | unchanged | +468 -19 |
| 0003 | [`254a63bc46ca`](https://github.com/athei/FEX/commit/254a63bc46caf24f06a65ad9623b6122c519d6c3) | unchanged | +392 -331 |
| 0004 | [`ec9031413c3e`](https://github.com/athei/FEX/commit/ec9031413c3ec75d2191e7fe18d4688a015ca22f) | unchanged | +937 -188 |
| 0053 | [`4f5a5c6dfaaa`](https://github.com/athei/FEX/commit/4f5a5c6dfaaa39b4350b882b9e85f885b7e0052d) | unchanged | +3 -1 |
| 0054 | [`9c727f4f0cd1`](https://github.com/athei/FEX/commit/9c727f4f0cd1c189d414e9a2740a5d3ab25511fd) | unchanged | +113 -103 |

Four of these fixes have no test that fails without them; we only read the faults in the source: Wine `0110` (a
controller that is unplugged), FEX `0053` (the slot of `errno`), FEX `0054` (its test in `races` also passes without it)
and FEX `0055` (the owner of a heap).

FEX `0056` is ours: a thread that ended took the lookup cache of a new one off a list, and the program stood still.
`stress.sh` starts and ends threads for it (`starts`): 6 of 6 runs hung before, 0 of 10 after.

FEX `0055` is ours. Broyojo found that fault and fixed it in [Hadron](https://github.com/Broyojo/hadron), in
`patches/fex/External/rpmalloc/0001`.

Both licenses allow redistribution with source and notices.

To depend less on these patches: `0003`, `0015`, FEX `0002` and FEX `0004` are most of the work, and
replacing them means writing the arm64 macOS signal, memory and suspend code again. The better way is
upstream. WineHQ already took one of these changes
([12716](https://gitlab.winehq.org/wine/wine/-/merge_requests/12716)), and FEX has a request that may
replace our `0005` ([6182](https://github.com/FEX-Emu/FEX/pull/6182)).
