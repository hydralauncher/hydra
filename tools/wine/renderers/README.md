# Direct3D renderers

Open-source Direct3D on Metal for Hydra's arm64 Wine on macOS, built from pinned
source. Nothing here uses Rosetta.

| API | Renderer | Way to the GPU | 64-bit | 32-bit | Reaches |
|---|---|---|---|---|---|
| D3D9, D3D8 (32-bit) | **mtld3d** | Metal | yes | yes | shader model 3 |
| D3D10, D3D11 | **DXMT** | Metal | yes | yes | feature level 11_1 |
| D3D12 | **vkd3d-proton** | Vulkan on KosmicKrisp | yes | no | 12_0, shader model 6.6 |
| D3D9 | D9MT | Metal 4 | yes | no | shader model 3 |
| D3D12 | DXMT | Metal | yes | no | 11_1, shader model 6.0 |
| D3D8 to D3D11 | DXVK | Vulkan on KosmicKrisp | yes | yes | 12_0 |

The first three are the default choice, the rest alternatives for single games.
KosmicKrisp is Mesa's Vulkan driver for Metal 4. MoltenVK is built to compare with
it, but neither DXVK nor vkd3d-proton gets a device on it.

## Use

    ./build.sh                 # all, to out/renderers/<name>
    ./build.sh dxmt mtld3d     # some
    tests/build.sh             # the test programs
    tests/run.py               # the tests, on out/wine-arm64
    tests/run.py --only dxmt --wine <folder> --baseline --json <file>
    MESA_KK_DEBUG=no_fast_pow tests/run.py --only features-vulkan --wine <folder>    # a switch of KosmicKrisp
    tests/screen.sh            # what needs the screen or a quiet Mac; opens windows
    HYDRA_WINE_IDENTITY=<certificate> ./build.sh --sign    # sign what is installed

    ./set.sh next9d            # renderers from several commits, to build/renderers/next9d
    ./set.sh --check next9d <folder>    # whether a folder holds that set

`sets/<name>.json` names for each renderer the commit it is built from and the build that was
tested. `next9b` is commit c325f0f22 with the vkd3d-proton of 430513394 alone, without the
later changes to KosmicKrisp, DXMT and mtld3d. `next9d` is `next9b` with `mesa/0013`, `0016`
and `0019` in KosmicKrisp. `next10d` is `next9d` with `mesa/0020` to `0024` as well.
`next11d` is `next10d` with `mesa/0025` and `0026`.
`next12d` is `next11d` with `mesa/0027` and `0028`.
Three more each add one thing to `next12d`, to measure it alone: `next13d` faster arithmetic
and joined loads (`mesa/0029` to `0033`), `next13b` barriers by stage (`0034`, `0035`), and
`next13w` whole pipelines for what is drawn often (`0036`).
`next12s` is `next12d` with `mesa/0040` to `0042` of the speed track: each descriptor loaded once, and
one test for each sample.

A set that is built again gets other build numbers, and `set.sh` then ends with an error and
leaves it in `.<name>.new`: they are digests of the finished files, which hold the time of linking
and of signing, and in mtld3d the length of the build folder's path. For `next9b` the code of DXVK,
vkd3d-proton, D9MT, KosmicKrisp, MoltenVK and DXMT's DLLs came out the same.

`build.sh` downloads what `manifest.json` names, checks its SHA-256, applies
`patches/<source>/` and builds. For a git source the digest covers the content of
every file of the commit and its submodules (`lib/fetch.py` says how). Sources,
objects and logs go to `build/renderers`; nothing of them belongs in git.

### Requirements

An Apple silicon Mac with macOS 26 or later, Xcode with its Metal toolchain
(`xcodebuild -downloadComponent MetalToolchain`), llvm-mingw 20261215 (`LLVM_MINGW`),
rustup, and from Homebrew: `bash bison cmake flex glslang libclc llvm meson ninja
pkgconf python spirv-cross spirv-llvm-translator spirv-tools`. mtld3d gets a Rust
toolchain of its own under `build/renderers`; yours is not changed.

## Which side has which architecture

A renderer has a Windows side (PE) and mostly a Unix side (Mach-O).

- **Unix side: arm64.** It is loaded by Wine, which is a native arm64 process.
- **PE side for 64-bit games: ARM64X**, in `lib/wine/aarch64-windows`. An x86_64
  process of an arm64 Wine is an ARM64EC process, in which x86_64 and arm64 code
  call each other. An ARM64X file holds an ARM64EC half for it and an ARM64 half
  for native programs. The renderer thus runs natively, and only the game's own code
  goes through FEX. The tests show it: the DLLs' files say ARM64, their
  images in the x86_64 process say 8664.
- **PE side for 32-bit games: i386**, in `lib/wine/i386-windows`. Windows has no
  counterpart of ARM64EC for 32-bit code, so FEX emulates these DLLs like the game.
  A renderer for old games should therefore do its work on the Unix side. mtld3d
  does: its PE half records commands, and native threads translate and submit them.
  DXVK does nearly all of its work in the PE half.

An x86_64 build of the PE side would work and be emulated whole. None is made.

| Renderer | aarch64-windows | i386-windows | arm64 Mach-O |
|---|---|---|---|
| mtld3d | ARM64X | i386 | `mtld3d.so` |
| DXMT | ARM64X | i386, no D3D12 | `winemetal.so` |
| D9MT | ARM64EC, not for native arm64 programs | none upstream | `d9mtmetal.so` |
| vkd3d-proton | ARM64X | none | none, uses `winevulkan` |
| DXVK | ARM64X | i386 | none, uses `winevulkan` |
| KosmicKrisp, MoltenVK | | | the driver, and the Vulkan loader |

## Layout, and choosing per game

    out/renderers/<name>/renderer.json                APIs, DLLs, files with hashes, licences
    out/renderers/<name>/lib/wine/<arch>/...          laid out as in Wine
    out/renderers/<name>/share/licenses/

A renderer is a folder that nothing else depends on, so another one, such as Apple's
D3DMetal, can be put beside these. To start a game with some of them, a launcher takes
the chosen ones, then what their `needs` name, and sets for the process:

| From `renderer.json` | To set |
|---|---|
| `lib/wine` of each, in that order | `WINEDLLPATH_PREPEND`, joined with `:` |
| `env` | each variable as it is |
| `vulkan` | `VK_DRIVER_FILES`, the absolute path of that file |
| `cache` | see below |

Nothing is copied into Wine or the prefix. D3D10 to D3D12 have to come from one choice,
since they share `dxgi.dll`. vkd3d-proton uses DXVK's, which is why it `needs` it.
`with-renderer.sh` of the runtime does all of this but `cache`; `chosen()` in
`tests/run.py` does that too.

### Shader caches

`cache` maps a variable to a path below a folder that belongs to one game and one build
of one renderer:

    <root>/<game>/<name>-<build>/

`<root>` is the launcher's choice, `<game>` any name that is unique, and `<build>` the
`build` of `renderer.json`. The launcher **creates that folder, with its parents**, and
sets each variable to it joined with the path given; `.` is the folder itself. Always
as an **absolute Unix path**, `/Users/...`, never `C:\...` or `Z:\...`, and without a
relative part. What is below the folder, the renderer creates.

| Renderer | Variable | Path | It is | Holds |
|---|---|---|---|---|
| DXMT | `DXMT_SHADER_CACHE_PATH` | `.` | folder | translated shaders, `shaders_<version>.db` |
| mtld3d | `MTLD3D_SHADER_CACHE_PATH` (our patch) | `.` | folder | translated shaders and pipelines |
| D9MT | `D9MT_AIR_CACHE` | `air.sqlite3` | **file** | translated shaders |
| D9MT | `D9MT_PSO_ARCHIVE_DIR` | `pso` | folder | Metal pipelines |
| D9MT | `D9MT_STATE_CACHE` | `state` | folder | which pipelines to make at the start |
| vkd3d-proton | `VKD3D_SHADER_CACHE_PATH` | `.` | folder | `vkd3d-proton.cache` |
| DXVK | `DXVK_SHADER_CACHE_PATH` | `.` | folder | its cache; it makes only the last folder itself |
| KosmicKrisp | `MESA_SHADER_CACHE_DIR` | `.` | folder | translated shaders and pipelines |

With vkd3d-proton chosen, three folders and variables are thus set: its own, DXVK's and
KosmicKrisp's.

**An update empties nothing.** `build` is a digest of the renderer's files, leaving code
signatures out, so another build gets another folder and cannot read what an older one
wrote. Signing again keeps the folder. Folders of other builds can be deleted whenever
the game does not run, as can all of them: they are only made again.

**Metal has a cache of its own**, of machine code, under `$(getconf
DARWIN_USER_CACHE_DIR)`. macOS looks after it, and nothing of it depends on our builds.
DXMT and D9MT ask for a place per game, `dxmt/<exe>/com.apple.metal`. Metal only takes
that before its first use in a process, and with a display winemac has listed the GPUs
through Metal before `dxgi.dll` is loaded. DXMT then logs `Failed to set Metal cache path,
fallback to system default`. That line is **harmless, and has nothing to do with
`DXMT_SHADER_CACHE_PATH`**: the pipelines go to the place shared by all programs of this
Wine instead. In that state, new processes needed for the same 48 shaders:

| | ms |
|---|---|
| First run | 654 |
| Again, with both caches | 27 |
| Again, with Metal's cache only | 129 |

### Which one for a game

| API | First choice | If that fails | Known not to work |
|---|---|---|---|
| D3D12 | vkd3d-proton, with DXVK's DXGI, on KosmicKrisp | DXMT, only for a game content with feature level 11_1 | Ray tracing, mesh shaders, feature level 12_1. 32-bit programs |
| D3D11, D3D10 | DXMT | DXVK on KosmicKrisp | Tiled resources in DXMT |
| D3D9 | mtld3d | DXVK on KosmicKrisp; D9MT for 64-bit programs | More than four samples per pixel |
| D3D8 | mtld3d for 32-bit programs, DXVK for 64-bit ones | DXVK | |
| D3D7 and older, DirectDraw | Wine's own, on OpenGL | | |
| OpenGL | Wine's own, on Apple's OpenGL 4.1 | | OpenGL 4.2 and later |
| Vulkan | KosmicKrisp | MoltenVK, not for DXVK or vkd3d-proton | Ray tracing, mesh shaders |

D3D10, D3D11 and D3D12 share one DXGI, so one choice has to answer all of them in a process.
DXMT's folder holds a `d3d12.dll` too and must not come before vkd3d-proton's. A launcher and
its game are separate processes and can have separate choices.

What a renderer lacks it refuses with an error, so that the game can take another path, and
says so in its log once. `tests/src/asks*.cpp` ask for such things. DXMT's answers to `CheckFeatureSupport`
about formats and feature levels are what its own calls then accept.

## Frame record

`frames/` is a library, not a renderer. Wine's Mac driver loads it when `HYDRA_FRAME_LOG` is
set to the absolute Unix path of an existing folder, and it writes `frames-<pid>.jsonl` there,
the same for every renderer and for OpenGL. Nothing is written about a program that shows no
picture. If the folder cannot be written to, the game runs on without a record.

| `type` | When | Fields |
|---|---|---|
| `start` | first picture | `v` 1, `t`, `pid`, `program`, `renderer` (`dxmt`, `mtld3d`, `d9mt`, `kosmickrisp`, `moltenvk`, `opengl`, `unknown`; DXVK and vkd3d-proton appear as the Vulkan driver below them), `hist_ms`, the edges of `hist` |
| `second` | each second with pictures, for each layer | `t`, `layer`, `frames` asked for, `shown` on the display, `missed` (macOS had no drawable to give), `ms` and `ms_max` between shown pictures, `hist`, `gpu_ms` for each frame, `w`, `h`, `vsync`, `memory_mb`, `metal_mb`, `thermal` (0 to 3) |
| `hitch` | a picture 25 ms and 2.5 times later than usual, 20 a second at most | `t`, `layer`, `ms`, `usual_ms` |
| `full` | at 20 MB, after which nothing follows | |
| `end` | the program ended by itself | `t`, `frames`, `shown`, `hitches`, `hist` |

`t` is Unix time in ms. `hist` has one count more than there are edges, for what is above the
last. A program that is killed leaves no `end`. In a hidden window nothing is shown, and `ms` is
`null`. For OpenGL the time is that of the swap, not of the display. `gpu_ms` is the GPU time of
the whole process, from the driver's own count, divided by its frames.

Counting and writing happen on a thread of their own. In a small window at 120 pictures a second
the process took 0.54 ms of the CPU for each with the record and 0.49 without, five runs of 4 s
each in turn, where the runs themselves lay between 0.39 and 0.58 (M4 Pro).

## What Wine has to bring

Our runtime has all of it. Another Wine needs:

1. **Metal views for windows.** DXMT, mtld3d and D9MT present through
   `macdrv_functions`, or through `get_win_data`, `release_win_data` and
   `macdrv_view_{create_metal_view,get_metal_layer,release_metal_view}`, looked up in
   `winemac.so`. Upstream's exports neither.
2. **The Vulkan loader** `libvulkan.1.dylib`, and not `libMoltenVK.dylib`, which leaves
   no choice of a driver.
3. **winevulkan that fills `VkPhysicalDeviceLayeredApiVulkanPropertiesKHR`**. That of
   12.0-rc3 follows a pointer it never set, and vkd3d-proton crashes on it.
4. **32-bit processes**, for the i386 halves.

## Tests

`tests/src` has a program for each of D3D9, D3D11 and D3D12, built for x86_64, and for
i386 but D3D12. Each makes a device, prints the adapter and what it supports, draws
into a 64x64 target, reads it back and compares **every pixel** with values computed
on the CPU. They cover clears, triangles, indices, textures, depth, blending,
occlusion queries, the fixed pipeline and SM2 and SM3 in D3D9, geometry, hull and
domain shaders, compute with shared memory, atomics and typed stores, and in D3D12
DXBC and DXIL, `ExecuteIndirect`, wave operations and 64-bit integers.

`swapchain-*` tests what engines ask of a swap chain, a factory and an output beside
drawing, and the pixels presented for each rotation and source size, for DXMT. It needs no
screen: `native/surface.m` gives DXMT a Metal layer that is in no window.

`selfread-d3d9` samples the render target it draws into, and has to give the picture that a
copy of the target gives. Run for mtld3d alone, with `color.copySelfRead`: DXVK and D9MT give
wrong pixels along the GPU's tiles when the draw reads beside its own pixel. `aliased-d3d9`
draws random passes through two depth textures that share their contents
(`depth.aliasSameSize`), and compares them with passes through one.

`video-d3d11` writes NV12 and P010 textures by every way D3D11 has, and reads them back by a
copy and by a shader. `movie-d3d11` plays a small H.264 film as games do: Media Foundation gets
the game's device and has to return the film's frames as textures of it, and then as shared
textures that a second device opens: asked for at the reader, as Unity does on AMD's GPUs, and
at its decoder, as Unity does on all others. `native/clip.m` makes the film. `shared-d3d11` shares
textures, with and without a keyed mutex, and fences between two devices of one process.

`revoked-d3d11` waits for a fence that nobody signals until Metal gives the command queue up,
as it does after GPU hangs, and looks whether the device goes on. It hangs nothing.
`removed-d3d12` has a D3D12 device removed by a wrong call, and asks whether `Present` says so.
`shared-d3d12` creates a texture, a buffer and a fence to share, uses them, and asks for handles.
Sharing itself fails for now, which is not an error of the test: it has to fail with an error code
and not end the process, which is what `vkd3d-proton/0002` is for.

`features-vulkan` holds what games ask of Vulkan. Two of its shaders are after those of game
engines: `vulkan_clusters.glsl` elects one fragment of a subgroup to write, as Godot sorts its
lights, with one, two and four samples, and `vulkan_queue.comp` has groups wait at a queue, as
Unreal 5 culls. The second passes on an M4 Pro without Mesa's cure for such queues, too
(`MESA_KK_DISABLE_WORKAROUNDS=28`), so it does not show that the cure works. `vulkan_loads.comp`
loads neighbouring words at and past the end of a buffer, joined and one by one, and between stores.
`vulkan_math.comp` compares shifts, powers, divisions and the bits of a NaN with the CPU.
`remade-vulkan`, with `--windows`, asks whether a swap chain in a window that Wine scales stays
optimal, and makes swap chains and surfaces again and again.

`native/passes.m <driver> [vkd3d]` draws frames whose passes are known and compares them with what
`MESA_KK_DEBUG=passes` logs. It also draws with indices inside, at and far past the bound range;
with `vkd3d` the driver uses its settings for vkd3d-proton. It takes 12 seconds and opens no window.

`native/samplers.c <driver> [same]` reads a texture through plain, min/max and border samplers, once
as immutable samplers and once from descriptors, and compares every value and the lengths of the
shaders. `same` is for `MESA_KK_DEBUG=no_static_samplers`. It opens no window.

`native/barriers.c <driver> [vkd3d] [merged]` hands words from job to job through every pair of
stages, with several barriers in one command, through stages without work and across command buffers.
Each case runs again without each of its barriers and says whether it notices. On an M4 Pro none can
show a missing barrier from fragment to compute work or to a copy. It also looks whether vertex work
waits for fragment work that no barrier names, and lets two images take turns in the same memory.
`vkd3d` turns on what KosmicKrisp only does for that engine; `merged`
is for drivers without `mesa/0034` and `0035`, or `MESA_KK_DEBUG=merged_barriers,alias_visibility`. It
opens no window.

`native/zeros.c <driver>` runs one shader that keeps signed zeros, with and without `MESA_KK_DEBUG=no_fp_math_ctrl`,
and compares every bit. The two shader texts have to differ. It opens no window.

`native/lateword.c <driver> [devices]` makes a device's first sampler with a custom border before and after
work is recorded, and after it is submitted, and looks whether the shaders notice. It is for drivers
whose shaders skip the emulation until such a sampler exists. With `MESA_KK_DEBUG=direct_two_bodies,no_special_word`
every draw and every plain dispatch has to fail there, but none with a barrier or memory of its group.
It opens no window.

`native/bodies.c <driver>` gives the same plain samplers to both bodies of a fragment and of a compute shader, on a
device that never made a sampler for the emulation and on one that did, and wants every bit equal. Run it with
`MESA_KK_DEBUG=direct_two_bodies`. `quadsplit` can't tell the bodies apart, because it always has such a sampler;
`lateword` and this one do.

`native/late.c <driver>` uses pipelines until the driver has compiled them once more, and wants the same pictures
before and after, the number of them that the log should tell, and none for shaders that write depth or are
used a few times. It destroys a device while others wait. Run it also with `no_two_bodies`, `direct_two_bodies`,
`no_compute_bodies`, `no_late_pipelines` and `no_specialization` in `MESA_KK_DEBUG`.

`native/helpers.m` looks whether helper pixels at the edges of triangles answer `quad_broadcast`, also for
discarded pixels and for each sample. It uses only Metal and opens no window.

`native/joined.c <driver>` times loads of neighbouring words from uniform and storage buffers. Compare
runs with `MESA_KK_DEBUG=no_joined_loads` and `join_constant_loads`. It opens no window.

`native/allocators.c` looks whether KosmicKrisp gives the memory of large command buffers back,
and whether many pools that take turns need more than the few in use at a time, also when a large
command buffer comes by now and then. It also reads back whether the work in a command buffer
that the driver splits keeps its order. It runs without Wine.

`native/pipelines.c` draws with one pair of shaders to six color formats, and fails if the five after
the first take more than half of its time to compile. It also checks every pixel, counted invocations,
and indirect draws before and after the driver has their pipelines, and draws often enough for `next13w`
to swap in whole pipelines. `native/specialized.m` asks Metal
itself whether a specialized pipeline draws the same bytes as one compiled whole, and as fast; `run.py`
does not start it.

`tests/run.py` makes a fresh prefix under `build/renderers/tests` for each renderer
and ends with 0 only if all cases passed. A case also has to prove who answered: the
timestamp and size in the headers of the mapped D3D modules must be those of the
renderer's own files, and for Vulkan the loader has to name our driver.

`fixed-d3d9` checks the fixed pipeline of D3D9 by colours worked out from its documentation:
22 texture operations in a first and in a second stage, eight stages, fog, alpha test, two
kinds of light, coordinates and cube textures. Bump maps, spot lights, exponential fog and
vertex blending are not in it.

The `x87-*` programs are three of the i386 tests compiled without SSE. Clang computes with
SSE2 for i686, so the others say nothing about the x87 unit, with which old games compute.

`native/glass.m` can keep the frames of any program that loads `hydraglass.dll`, and
`tests/pictures.py` compares two such recordings, for example of one game on two builds of Wine.

`tests/faults.py` goes through a video or a folder of pictures of a game's window and marks
black boxes, black frames between lit ones, and parts that go dark for one or two frames. Bars,
cuts, fades and flashes of light do not count. `--test` checks it with made-up faults. It needs
10 pictures per second or more, except for boxes, and it does not see a box in a picture that is
black round it, nor boxes of under 24x16 pixels. Boxes at the edge of the picture that are
hardly higher than that are only listed (`--all`), as they are mostly dark ground.

The suite draws offscreen, on Wine's null driver, and shows nothing. Only `--windows`
opens windows: small ones, that cover others for some seconds each. Those tests present
with vertical sync on, off and at half rate, resize the window, and look at the pixels
of the drawables and at the times Metal says they were shown. `--fullscreen` adds full
screen, and is refused while the screen is unlocked, unless `RENDERERS_SCREEN_FREE=1` says
that nobody is using it. Two windows present in turns, each with a device of its own.

`--caches` checks the section above: every folder is filled, a second run is faster, and
another build leaves the old folder alone. It also lets a program crash with `d3d9.dll`
loaded and no device made, and looks where mtld3d's report went. Every case fails if a
renderer writes anything beside the program. `--speed` compares scenes between renderers,
and calls its numbers provisional when something else keeps the Mac busy. `--lab` writes
the manifest for `tools/wine/lab`. `tests/display`, built by `tests/build.sh`, shows
that DXMT reads a display's colours again after each kind of change.

The shaders are in `tests/shaders`. `bytecode.h` is made by `generate.sh`, which names
the compilers: vkd3d-compiler 2.2 for DXBC and D3D9 bytecode, DXC 1.10.2611 for DXIL.

### Before and after

`tests/before_after.py <before> <after> --windows` compares two builds of DXMT, in turns,
on a Mac that does nothing else: the speed scenes, the cost of asking for the display, and
the even or uneven pace of a game's frames on the display, with vertical sync alone and
held to 60 frames a second. Without `--windows` it opens none and leaves the pace out.

## Status

On 25 December 2026, on an M4 Pro with macOS 27.3, with our Wine built at 19:58 UTC
(12.0-rc3, 36 patches):

| Case | Offscreen, checks | In a window, frames given / shown |
|---|---|---|
| mtld3d/d3d9-x86_64 | pass, 16 | pass, 442 / 382, on 26 December with `0004` |
| mtld3d/d3d9-i686 | pass, 16 | pass, 442 / 374, likewise |
| d9mt/d3d9-x86_64 | pass, 16 | pass, 659 / 417 |
| dxmt/d3d11-x86_64 | pass, 16 | pass, 748 / 512 |
| dxmt/d3d11-i686 | pass, 16 | pass, 752 / 514 |
| dxmt/d3d12-x86_64 | pass, 17, and 1 known failure | pass, 748 / 500 |
| vkd3d-proton/d3d12-x86_64 | pass, 20 | pass, 750 / 520 |
| dxvk/d3d9-x86_64 | pass, 16 | pass, 665 / 428 |
| dxvk/d3d9-i686 | pass, 16 | pass, 665 / 443 |
| dxvk/d3d11-x86_64 | pass, 21 | pass, 754 / 513 |
| dxvk/d3d11-i686 | pass, 21 | pass, 757 / 523 |

Without vertical sync more frames are given than a display can show, so the two numbers
differ. The proof in a window is the drawable's pixels and Metal's own times; no picture
of the screen was taken. Full screen passed on an older build for D9MT, DXMT,
vkd3d-proton and DXVK, and has not been tried again with mtld3d's present settings.

mtld3d, D9MT and DXMT also ran under Metal's API validation (`MTL_DEBUG_LAYER=1`), which
reported nothing.

## Known failures

- **DXMT D3D12 stops at feature level 11_1** and shader model 6.0, without wave
  operations. Many D3D12 games ask for 12_0. `run.py` lists this check as known.
- **DXVK and vkd3d-proton refuse MoltenVK**: `Device does not support required feature
  'geometryShader'`. Khronos has also ended MoltenVK's development in favour of
  KosmicKrisp.
- `AtomicCopyBufferUINT` does nothing in vkd3d-proton: it is a stub there.
- vkd3d-proton on KosmicKrisp offers no ray tracing and no mesh shaders, and stops
  below feature level 12_1.
- DXMT does not offer min/max filtering.
- After a GPU error KosmicKrisp gives the Vulkan device up, as Vulkan allows, also when another
  program is to blame, and a game under vkd3d-proton or DXVK then has to start anew. DXMT goes on
  in D3D10 and D3D11, not in D3D12.
- DXVK on KosmicKrisp shares no textures or fences between devices: KosmicKrisp lacks Vulkan's
  external memory for Windows handles. DXMT does.
- Without vertical sync, D9MT and DXMT may present no faster than with it: 8.35 ms a frame at
  120 Hz. That is macOS: a plain Metal window with display sync off and three drawables does the
  same, 8.35 ms, and 3.5 ms with two. Earlier the same day the same renderers took 2.4 ms. What
  switches it is unknown. The checks `pacing_vsync_off` fail then. DXVK and vkd3d-proton on
  KosmicKrisp are not affected.
- DOOM Eternal and No Man's Sky are told that lines can be wide, and get lines of one pixel.
- D9MT gives its layer no colour space, so a wide-gamut display shows its colours too
  strong. mtld3d is set to sRGB in `renderer.json`.
- mtld3d draws SuperTuxKart with one or two pixels that differ from run to run, seen on the
  Wine build `next3` in the frames of its track `lighthouse`: 25 of 61 frames of one run, for
  example pixel (214, 95) of the half-size picture, by 1 to 12 of 255 in a colour. Other runs
  of the same build are equal in every pixel. It is not the emulator's arithmetic, as both
  variants appear with the same emulator. The cause is not known.
- D9MT and DXVK's D3D9 report an AMD graphics card to the game.
- Wine 11.23's `winebuild` writes placeholders for ARM64X DLLs without ARM64EC
  metadata, which x86_64 programs refuse. Copy the DLL itself into the prefix.

Two failures show only under `MTL_SHADER_VALIDATION=1`, and come from Apple's validation
rather than from the renderers. D9MT ends in an exception of the driver when a pipeline
is made while a `MTL4Archive` is loaded; with `D9MT_PSO_ARCHIVE=0` all checks pass. And
mesh draws out of an indirect command buffer draw nothing, which DXMT's D3D12 uses for
geometry shaders in `ExecuteIndirect`; a small Metal program without DXMT shows the same.

### DXGI in DXMT

What is still missing after `dxmt/0006`, and what asks for it. The calls of SDL 2 and 3,
Godot and ANGLE were read in their sources; Unity's and Unreal's are not public.

| Method | Now | Who minds |
| --- | --- | --- |
| `CreateSwapChainForComposition` | `E_NOTIMPL` | Needs DirectComposition, which Wine does not have. Godot goes on with an opaque window; ANGLE only asks when told to |
| `CreateSwapChainForCoreWindow` | `E_NOTIMPL` | Store apps only |
| `SetHDRMetaData` | Accepted and ignored, by upstream's choice | SDL 3. HDR is shown without the game's tone mapping hints |
| `IDXGISwapChain::GetFrameStatistics` | Counts frames, with times of 0 | ANGLE, for a Chromium extension |
| `IDXGIOutput::GetFrameStatistics`, `GetDisplaySurfaceData`, `SetDisplaySurface` | `E_NOTIMPL` | None found |
| `GetBuffer` over 0, D3D11 | `DXGI_ERROR_UNSUPPORTED` | None found. DXMT keeps one back buffer |
| `EnumWarpAdapter` | `DXGI_ERROR_NOT_FOUND` | ANGLE, when told to. There is no software renderer |
| `EnumAdapterByLuid` | Any LUID gives the first adapter | None: a Mac with Apple silicon has one |
| `RegisterOcclusionStatusWindow`, `...Event` | `E_NOTIMPL`, as on Windows 7 | None found |
| `DuplicateOutput` | `DXGI_ERROR_UNSUPPORTED` | Screen recorders |
| `SetBackgroundColor`, `DXGI_SCALING_NONE` | Kept, never seen: the picture is stretched | None found |

### D3D12 in DXMT

What is still missing after `dxmt/0015`. "Refused" means that the call does nothing, or returns
an error if it can, and that the log names it once.

| Method | Now | Note |
| --- | --- | --- |
| `ExecuteBundle` | Refused | Needs commands that can be recorded once and replayed. Godot calls it for secondary command buffers |
| `SetPredication` with a buffer | Refused | |
| `ResolveSubresourceRegion` for a part of a texture, or for other modes than the average | Refused | Metal only resolves whole textures; needs a shader |
| `CopyTextureRegion` from buffer to buffer | Refused | |
| `SetSamplePositions` | Refused | Reported as not supported |
| Render target views of buffers and of a second plane | Refused | |
| `CopyTiles`, `UpdateTileMappings`, `CopyTileMappings`, `GetResourceTiling` | Refused | Tiled resources, reported as not supported |
| `CreateReservedResource`, `CreateReservedResource1` | `E_NOTIMPL` | The same |
| Pipelines with stream output, mesh shaders, or both geometry and tessellation shaders | `E_NOTIMPL` | |
| `CreateStateObject`, `CreateCommandSignature` for rays and meshes | `E_NOTIMPL` | Ray tracing and mesh shaders, reported as not supported |
| `SetEventOnMultipleFenceCompletion` | `E_NOTIMPL` | |
| Shared handles, `OpenExistingHeapFrom...`, protected sessions, lifetime trackers, meta commands, `SetStablePowerState` | `E_NOTIMPL` | |
| Descriptor heaps in an i386 process | Ends the process | Never reached: there is no i386 D3D12 |

### Feature level 12_1

Unity 6 can refuse D3D12 below feature level 12_1 and then uses D3D11, as the game PEAK
does. `-force-d3d12` does not get past that. vkd3d-proton reports 12_0 here, and DXMT's
D3D12 11_1. What 12_1 needs, by Microsoft's list, and what Metal has by Apple's feature
set tables:

| Needed | Metal | vkd3d-proton on KosmicKrisp | D3D12 in DXMT |
| --- | --- | --- | --- |
| Rasterizer ordered views | Raster order groups, from M1 | Missing: no `VK_EXT_fragment_shader_interlock` | Missing: the converter drops the order (`dxbc_binding_rootsig.cpp`). It was reported all the same until our patch 0012. D3D11 does it |
| Conservative rasterization, tier 1 | Nothing on any chip | Missing | Missing, and reported so |
| Tiled resources, tier 2 | Placement sparse textures, from M2 | Yes | Missing |
| Min/max filters | From M5 | Yes, in the shader | Missing |
| Logic operations | Yes | Yes | Mapped in pipelines, but reported as missing, though 11_1 needs them |

Conservative rasterization would have to be made from triangles enlarged by half a pixel,
in KosmicKrisp through its geometry shaders in compute. Metal's compiler accepts raster
order groups on textures and buffers in a table of descriptors; whether they keep the
order there has not been run.

## Slow frames in a game

DXMT can write down where the time goes (our patch, D3D11 only):

    DXMT_PROFILE=/Users/.../game.jsonl FEX_PROFILESTATS=1 <the game>
    tests/stalls.py /Users/.../game.jsonl --over 50

The file has a line for each shader (cached or translated), each pipeline and each
frame. `stalls.py` names for each slow frame what took a third of it or more: shaders,
FEX's translator, the GPU or the display, the presenting thread's own work, other threads
of the game, or a wait that nothing explains, with what was read from the disk beside it. The clock is Unix time, to match with Metal's HUD log.

Each frame also has the CPU time of DXMT's two threads (`encode_cpu_ms`, `finish_cpu_ms`),
the passes it had and how many were merged into another (`render_passes`, `render_merged`
and so on), and `profile_ms`, what writing the file took for the frame before: 0.05 to
0.08 ms in the test programs. `thread_cpu_ms` is all that the presenting thread did, the game's
own work included, so it is an upper limit for DXMT's calls there.

`present_calls`, `encode_calls`, `finish_calls` and `other_calls` count the calls of the
Unix library by thread, and every 120 frames a line `calls` for each names the most
frequent. They follow the passes, not the draws, which cross as one list for each pass:
235 on the encoding thread for 10 passes, whether with 10 draws or 5000, and about 620
for 40. Most are fences and buffer bindings, sent one by one. The presenting thread makes one, and 3 to 4 for each new texture.

**Pipelines are compiled in the background already.** The first draw that needs one hands
its shaders and the pipeline to a pool of threads. The game's thread goes on; the
encoding thread waits when it gets to that draw, and the game only if it runs three
frames ahead of it. Compiling still later would mean leaving draws out, which shows as
missing objects. A list of the last run's pipelines is not kept: with filled caches,
328 pipelines of the game PEAK take 179 ms together, and an empty cache has no list.

**The first run is where a game stutters**, and part of that can be known in advance. DXMT
needs a second variant of a pixel shader when a game draws with it to an 8-bit target after
a target of another kind, as it rounds the colour itself for the first. In PEAK's first
run that was 22 of the 24 long waits after the level had loaded, 72 to 108 ms each, and the
first variant was 8 s old or more by then. With our patch 0011, DXMT makes the other variant
in the background as soon as it has seen both kinds of target, one for each pixel shader and
blend state (`d3d11_pipeline_siblings.hpp`). `DXMT_CONFIG="d3d11.compileSiblings=false;"`
turns it off. `stalls.py` says how many of these were needed.

Metal keeps what it compiled of a pixel shader for pipelines with another vertex shader,
depth format, topology or order of red and blue. It compiles again for another colour
format, blend state, write mask, sample count or number of targets.

The background work has the quality of service "utility". macOS refuses that to a thread
whose priority Wine has set, so a thread of our own does the work. When a draw needs a
shader that is being compiled there, the thread is hurried: without that, a draw waited for
up to 1.2 s on a busy Mac, and with it 15 ms at most with 28 busy threads on 14 cores.
Compiling the same again does not help, as Metal waits for the first. Making 64 pipelines
at once took 2.6 % from 14 busy threads, which is within the noise of that measurement
(-6 to 3 % with the background work off).

**32-bit games** pay for D3D11 calls in translated x86 code. `tests/run.py --only calls`
measures them. On an idle Mac, a draw with its usual changes took 355 ns of the game's
thread in an earlier version of that program, against 269 for a 64-bit game, which calls native code. It was 1,437 ns until the i386 DLLs were
built with llvm-mingw: Homebrew's i686 GCC has SJLJ exceptions, for which every function
with something to destroy registers itself in thread-local storage. Native code behind
thin i386 entry points would be slower, as one call into it costs 294 ns, and a draw makes
about 15. In Far Cry 3 the thread that presents was busy for 12 to 17 ms of a 13 to 18 ms
frame, and the GPU for 5 to 8. That was with the GCC build: some 1,600 changes of pipeline a
frame, worked out from the time the encoding thread took for them, and so at least as many
draws, which cost 3 ms or more of that thread. The same draws cost under 1 ms now. The rest of
the thread's time is the game's own code. `draws`, `maps`, `set_bindings` and so on count a game's calls in each frame.

`Failed to set Metal cache path` is harmless. macOS refuses another path once a process has
used Metal or OpenGL, as launchers do. Metal then keeps its default folder on the disk.

**Pacing.** DXMT lets the CPU run three frames ahead, or what the game sets with
`SetMaximumFrameLatency`. With vertical sync it asks Metal to show each frame for at
least one refresh, 8.3 ms at 120 Hz, and does not lock to the display. A game that needs
a little longer than that in some frames swings between 8.3, 12.5 and 16.7 ms.
`DXMT_CONFIG="d3d11.preferredMaxFrameRate=60;"` holds such a game at an even 16.7 ms; the
rate has to divide that of the display. The steps cost evenness and not speed: in Far Cry 3
a frame was made every 16.25 ms and shown every 16.25 ms, but the time from one frame to the
next changed by 5.1 ms on the display and by 2.0 ms where the game made it.

**`Unsupported swap effect 3 with backbuffer size 2`** only says that DXMT keeps one back
buffer whatever the game asks for. A game that reads buffer 1 of a flip-sequential swap
chain would get an error; rendering to buffer 0, as games do in D3D11, is unaffected.

**GPU times depend on the pace.** macOS lowers the GPU's clock when there is time left, so
a limit of 60 frames a second makes each frame's GPU time longer, not shorter. On an M4 Pro
the same work took 4.9 ms without a pause, 5.1 at 120 frames a second and 8.6 at 60. Only
times taken at the same pace, and best with the GPU always busy, can be compared. In between
it is no different: work of 5.9 ms at 120 frames a second took 6.8 at 82 to 94.

**Without vertical sync** macOS gives two drawables back at each refresh. A renderer that
waits for one before it goes on makes 240 frames a second at 120 Hz, whatever the game could
do. mtld3d waited inside `nextDrawable` for over 90 % of such a game's time. Now a finished
frame gives way to the next: Chocolate Doom's `-timedemo` went from 231 to 2,290 frames a
second, and a small test from 240 to over 8,000. The time from the start of a frame to the
display did not grow: 23 to 28 ms before, 19 to 27 after, in the same three scenes. With
vertical sync, and when the GPU is the limit, no frame gives way and nothing changed.
`waited` in `native/glass.m`'s records tells how long a renderer stood in `nextDrawable`.

**More threads for shaders.** `DXMT_CONFIG="d3d11.compileThreads=0;"` compiles on as many
threads as there are cores, less one, instead of four or five. It is off, because it helps one
thing and costs another. Longest frame while many new shaders arrive (test `burst-d3d11`, M4 Pro,
medians of 3 to 5 runs, x86_64 and i386):

| | Usual | `compileThreads=0` |
| --- | --- | --- |
| 64 shaders | 262, 206 ms | 102, 101 ms |
| 400 shaders | 555, 689 ms | 470, 475 ms |
| 256 shaders, 9 more threads at work | 740, 611 ms | 531, 524 ms |
| the same: time that the 6 busy ones of them wait for a core | 0.2, 0.3 % | 2.1, 2.8 % |
| 256 shaders in Metal's cache | 5.0, 5.1 ms | 6.1, 8.4 ms |

0, 2, 4 or 6 threads that do not give way to the game (`d3d11.compileFirst`), of 9 or 13, kept
busy threads waiting for 2.0 to 3.4 %. Five threads in all did not, but then 256 shaders took
longer than usual on i386, 695 ms against 624. A few shaders in each frame, with those nine
threads, gave a longest frame of 13 to 14 ms instead of 11. No game has been measured yet.

## Retina displays

A window is measured in points by default. On a Retina display each of its pixels covers
four of the display's, enlarged without smoothing (`kCAFilterNearest`), so text and edges
look coarse. There are two ways out, neither of them on by default:

| | What changes | Cost |
| --- | --- | --- |
| Full resolution | `RetinaMode`=`y` in `HKCU\Software\Wine\Mac Driver`, before the prefix starts. winemac then gives Windows programs twice the points, and DXMT follows without a change. The game has to choose the larger size itself | 4 times the pixels. A frame bound by its pixels took 3.3 times as long at 3456x2234 as at 1920x1080, 28 ms and 8.4 (M4 Pro) |
| MetalFX | `DXMT_METALFX_SPATIAL_SWAPCHAIN=1`; the game keeps its size, and DXMT enlarges the picture, by 2 or by `d3d11.metalSpatialUpscaleFactor` | 1 ms of the GPU for each frame at its full clock, from 1728x1117 to 3456x2234 (M4 Pro); more at the lower clock of an easy frame. The game's own text is sharpened, not redrawn |

`RetinaMode` holds for the whole prefix and always means 2, whatever display the window is
on: on a second display that is not Retina, a window has half its size, and its picture is
made smaller again. Neither way has been looked at on a display yet.

## Signing

`build.sh` signs every Mach-O file. `HYDRA_WINE_IDENTITY` names the certificate, as for
the runtime, by its name or SHA-1; without it the signature is ad hoc, which the app's
packer refuses in `--release`. `build.sh --sign [<name>...]` signs what is installed
again and writes the new hashes to `renderer.json`. Build the runtime after that, since
it checks KosmicKrisp against them. DLLs are not signed: macOS does not check them.

## Patches

| Patch | Why |
|---|---|
| `dxmt/0001` | Links `winemetal.so` without a built Wine; its symbols are found when Wine loads it. |
| `dxmt/0002` | Our fix of a bug the tests found: D3D12 draws without indices ignored the start vertex with geometry shaders, tessellation, and geometry shaders in `ExecuteIndirect`. |
| `dxmt/0003` | Writes down where the time of a frame goes, for `DXMT_PROFILE`. |
| `dxmt/0004` | `SetMaximumFrameLatency(0)` means the default, 3. DXMT waited for the GPU in every Present. |
| `dxmt/0005` | Keeps a display's colours. Each `IDXGIOutput` read the ColorSync profile, about 1 ms, and games ask for one in every frame. |
| `dxmt/0006` | Answers the methods of swap chains, factories and outputs that DXMT left out. SDL 2 and 3 give up D3D11, or crash with D3D12, without `SetRotation`. |
| `dxmt/0007` | Implements the small methods that D3D12 lacked. Godot could not make a buffer without `CreateCommittedResource1`. |
| `dxmt/0008` | Adds the CPU time of DXMT's own threads and the number of passes to that file. |
| `dxmt/0009` | Gives a `Gather` without an offset the offset 0. Left undefined, as in Godot's shaders, it crashed Metal's compiler and failed 15 pipelines of the game Thrive. `tan` was `sin` in SM6 shaders. |
| `dxmt/0010` | Counts the calls of the Unix library for that file. |
| `dxmt/0011` | Compiles the variant of a pixel shader for the other kind of colour target in the background, before a draw needs it. |
| `dxmt/0012` | D3D12 no longer reports ordered views, which it does not keep. |
| `dxmt/0013` | Counts draws, maps, updates and changes of state in each frame for that file. |
| `dxmt/0014` | `d3d11.compileThreads=0` compiles on more threads, off by default (More threads for shaders). |
| `dxmt/0015` | Answers "not supported" where DXMT ended the process, with one line in the log for each, and implements `UpdateSubresource` of staging resources. |
| `dxmt/0016` | Video textures in D3D11: NV12, P010 and P016. Media Foundation decodes films into them; without them Resident Evil 2 waits for its first film for ever. |
| `dxmt/0017` | Shares video textures, and fences on devices with video support. The engine Unity plays films on a second device; Hollow Knight's intro stayed black. |
| `dxmt/0018` | Goes on with a new command queue when Metal ignores the old one after GPU errors, where the picture stood still for good, and counts errors in the log instead of writing each. |
| `dxmt/0019` | Keeps the clears and first contents of resources when the heap for commands is full. They were dropped. By cyy. |
| `dxmt/0020` | Render target views of buffers in D3D11. By Alexander Theißen. |
| `dxmt/0021` | Reports only the buffer view formats that Metal has, and reads R32G32B32 and B8G8R8X8 buffers rightly. By Alexander Theißen. |
| `d9mt/0001` | Offers four samples at most, not eight, with which Metal ends the process, and no depth format or ATI2 as a colour target. |
| `mtld3d/0001` | Takes `unix_lib.o` from upstream Wine's i386 `libwinecrt0.a`. |
| `mtld3d/0002` | `MTLD3D_SHADER_CACHE_PATH` places the shader cache, which was beside the game's program. |
| `mtld3d/0003` | A present that waits for a drawable while its window is hidden is given up. The game stood still for a second now and then. |
| `mtld3d/0004` | Without vertical sync, a finished frame that still waits for a drawable gives way to the next. A game got at most two frames for each refresh, 240 a second at 120 Hz. |
| `mtld3d/0005` | The log and crash reports go where `MTLD3D_CONFIG_LOG_DIR` says, a Windows path, from the moment `d3d9.dll` is loaded. Without it they go to Wine's output. Nothing is written beside the game. |
| `mtld3d/0006` | Logs each texture that a draw samples while it draws into it, and vertex shaders that sample an attachment. `color.copySelfRead=true` gives such a draw a copy of its target, without which pixels along the GPU's tiles come out wrong when it reads beside its own pixel. Off by default: each copy costs a pass break and a full-surface copy. |
| `mtld3d/0007` | Clears depth textures that shaders can read when they are made. GTA IV with FusionFix reads one before it writes it. By Alexander Theißen. |
| `mesa/0001` | Offers headless surfaces, for sessions without a display. |
| `mesa/0002` | Compiles shaders 4 to 6 times faster, by reading textures through functions of the Metal compiler that Apple does not document. If Metal refuses them, the driver uses the documented ones. |
| `mesa/0003` | Reads SPIR-V without the system calls that `setjmp` makes on macOS to save the signal mask. |
| `mesa/0004` | Sees texture views that are made after the commands that read them were recorded, which Direct3D 12 allows; they read as zeros. Costs about 35 ms when a game's device is made. Gives Red Dead Redemption 2 the linear 3D, mipmapped and array images that it creates without asking, as optimal ones (found by Gauthier Piarrette, KhronosGroup/MoltenVK#2825), and a memory type that is not host visible. |
| `mesa/0005` | Refuses host memory that is not mapped. A null buffer got into the residency set, and Metal crashed at the next submit. |
| `mesa/0006` | Subgroups in vertex, tessellation and geometry shaders, each invocation alone in its own, without which DOOM Eternal does not start. Reports `wideLines` to DOOM Eternal and No Man's Sky alone, and says so in the log. |
| `mesa/0007` | At more than one sample, keeps subgroup operations in the loop over the samples that Metal makes, and elects only threads that can write. Godot lost lights in squares of 32 pixels; a loop over the values of a subgroup could hang the GPU. |
| `mesa/0008` | Logs the full text of command queue errors, and the first four after the one that lost the device. |
| `mesa/0009` | Shares command allocators between the pools of a device once they are reset, which nothing did before. Each Metal command buffer takes 0.5 to 2.3 MB of one, which Metal does not count, and every pool kept the most it had needed: 11 GB in Black Myth: Wukong. How pending command buffers are counted is Sercan Firat's, from patch 0064 of [NivoVK](https://github.com/nivogli/nivovk). Releases large allocators above 2 GB in all (`MESA_KK_ALLOCATOR_BUDGET_MB`, 0 for no limit). `MESA_KK_DEBUG=memory` logs every five seconds what they hold, the footprint and how busy the GPU was. |
| `mesa/0010` | Joins loads of neighbouring words of a buffer, up to four, into one with one check against its end. Direct3D shaders load word by word, and Metal's compiler does not join loads behind different checks. Words that straddle the end still come one by one. |
| `mesa/0011` | Powers as `exp2(log2(a) * b)`, which Vulkan allows and Metal's `precise::pow` is several times slower than. From NivoVK, by Sercan Firat, as the next four. |
| `mesa/0012` | 32-bit division with `fast::divide`, within the 2.5 units that Vulkan allows. |
| `mesa/0013` | Masks the count of 8 and 16-bit shifts. |
| `mesa/0014` | Keeps the guard against a kernel panic of macOS 26 on when more memory than its limit is in use. |
| `mesa/0015` | Drops the care for signed zeros where nothing can see them, which cost several operations in each `min` and `max`. |
| `mesa/0016` | Keeps the bits of NaN constants. Mesa !46688. |
| `mesa/0017` | Lets the shader cache grow to 8 GB, at most a tenth of the free disk, where 1 GB was the limit. Detroit: Become Human needs more, and compiled again at every start. |
| `mesa/0018` | Moves a recording on to another command allocator after about 16 MB, and to another Metal command buffer after about 4 MB. An allocator keeps the size of its largest work, so with `mesa/0009` alone each of them grew to it in time. |
| `mesa/0019` | A swap chain that had another size than its window from the start is meant to be scaled, and stays optimal. DOOM Eternal made a new surface for every `VK_SUBOPTIMAL_KHR`, each frame, and left the old ones behind. |
| `mesa/0020` | 64-bit floats, which Metal does not have, with Mesa's software floats. DOOM Eternal uses them in one shader without asking. Mends their rounding: of 65536 products 9249 were one unit off, and half of those below the smallest normal number. |
| `mesa/0021` | `MESA_KK_DEBUG=memory` also logs how many compiles run, the most at the same time, and the number and time of each kind. |
| `mesa/0022` | One text of each fragment shader in the cache. There was a second one, for counting invocations. |
| `mesa/0023` | Compiles the pipelines for indirect command buffers when a draw first wants one, in a thread. Every pipeline was compiled for them, and those that Metal refuses twice. |
| `mesa/0024` | Compiles a pair of shaders once and specializes the pipeline for each set of color formats. Resident Evil Requiem makes 15147 pipelines of 4455 pairs. Costs 0 to 5 % of the GPU's time in a test. `MESA_KK_DEBUG=no_specialization` compiles each one whole. |
| `mesa/0025` | `MESA_KK_DEBUG=passes` logs every five seconds what an average frame's render passes are made of: commits, passes that go on with the targets of the one before, what broke passes and why, loads and stores, barriers, and the longest passes with their times. |
| `mesa/0026` | No longer copies 16-bit indices for vkd3d-proton's indirect draws, which split the render pass each time. Metal checks the range by whole words, so an index in the same word as the end of the range is read where D3D12 wants a 0. Those after it are 0 as before. |
| `mesa/0027` | `MESA_KK_DEBUG=passes` gives compute encoders their own shader and number of dispatches, not those of the pass before, and logs the samplers that shaders emulate and the attachments by format and usage. `no_minmax` and `no_custom_border` leave one emulation out, for measuring only: the picture is wrong. |
| `mesa/0028` | Leaves the code for min/max reduction and custom borders out where a shader's static samplers need none of it. `MESA_KK_DEBUG=no_static_samplers` turns that off. |
| `vkd3d-proton/0001` | `Present` reports a removed device. It always succeeded. |
| `vkd3d-proton/0002` | Shared resources and fences no longer call Vulkan functions that Wine's Mac driver lacks, which ended the program. By Alexander Theißen. |
| `vkd3d-proton/0003` | Wakes the right thread when several wait for a queue, which could hang for good. By Alexander Theißen. |
| `dxvk/0001` | Finds a pending clear of one plane of a video texture before a copy. |

Patches by others name their author, link and licence in their first lines.

No test here shows the faults that `dxmt/0019` to `dxmt/0021`, `mtld3d/0007`, `vkd3d-proton/0002`
and `vkd3d-proton/0003` fix. They were taken after reading them, and the other tests only show
that they break nothing which is tested.
`shared-d3d12` is the exception for `vkd3d-proton/0002`: without it, the first shared texture ends the
program in `vkAllocateMemory`, so that nothing is seen of the buffer and the fence.

Candidate, not taken: [41c1f6c7d](https://github.com/athei/dxmt/commit/41c1f6c7ddcaa0acd84855675f1d2099489769f9)
of athei/dxmt, by dttdrv, LGPL-2.1. DXMT keeps a wrong note of whether a texture can be written
elsewhere when it is bound over another one. No game that we test needs it, and its author also
writes Mullion, from which we take no code; look at it again after 0.0.1.

Do not send these upstream as they are. DXMT does not take code made with AI, and
DXVK and vkd3d-proton want people, not tools, to write to them. A bug report by a
person is welcome.

mtld3d takes changes "written by hand or with an agent" (its `CONTRIBUTING.md`), one per pull
request, with its cause, the alternatives and how it was checked. `make check` and `make test`
have to pass, and `make test` needs its arm64 Wine. Our patches have not been through either,
and 0005 changes a default that its author chose.

## Licences

Each `out/renderers/<name>/share/licenses` holds the texts to ship.

| Source | Licence |
|---|---|
| DXMT | LGPL-2.1-or-later after v0.80 (MIT before) |
| mtld3d | Zlib |
| D9MT | Zlib; its bridge LGPL-2.1-or-later |
| dxbc-spirv | MIT |
| vkd3d-proton | LGPL-2.1-or-later |
| DXVK | Zlib |
| Mesa KosmicKrisp | MIT; its software floats from Berkeley SoftFloat, BSD-3-Clause |
| Vulkan loader and headers, MoltenVK | Apache-2.0 |
| LLVM 15, linked into `winemetal.so` and `d9mtmetal.so` | Apache-2.0 with LLVM exceptions |
| Wine's `winecrt0`, linked into PE files | LGPL-2.1-or-later |

LGPL parts must stay replaceable and their source, with our patches, on offer. The
separate DLLs, `manifest.json` and `patches/` are meant to give that.

A patch is under the licence of the project it changes, whose text is beside it in `patches/`.

No file that people get holds a path of the Mac that built it: `lib/neutral.py` replaces them,
and `lib/stage.py` refuses a file with the home folder or this one in it.

KosmicKrisp is built from `athei/mesa`, a branch with features DXVK and vkd3d-proton
need. How to build it in two stages, and mtld3d outside its bundle, was learnt from the
documentation and scripts of [Mach9](https://github.com/athei/mach9) (Zlib). No code of
NotProton or MetalSharp-Wine, and nothing of CrossOver's binaries, was used.
