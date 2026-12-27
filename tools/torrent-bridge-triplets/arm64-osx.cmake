# vcpkg's arm64-osx triplet for the torrent bridge, pinned to the macOS
# version the app supports: without it every library targets the build
# machine's SDK and won't load on an older system. VCPKG_OVERLAY_TRIPLETS
# points here when the bridge is built (docs/development.md, "Building on
# macOS"). It isn't in tools/vcpkg-triplets, whose files are part of the
# Windows FFmpeg cache key, nor in the bridge's folder, where a change makes
# every platform's prebuilt bridge stale.
set(VCPKG_TARGET_ARCHITECTURE arm64)
set(VCPKG_CRT_LINKAGE dynamic)
set(VCPKG_LIBRARY_LINKAGE static)
set(VCPKG_CMAKE_SYSTEM_NAME Darwin)
set(VCPKG_OSX_ARCHITECTURES arm64)
set(VCPKG_OSX_DEPLOYMENT_TARGET 26.0)
set(VCPKG_BUILD_TYPE release)
