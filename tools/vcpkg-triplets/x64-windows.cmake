# vcpkg's x64-windows triplet, release only. CI and the packaging workflow
# point VCPKG_OVERLAY_TRIPLETS here so vcpkg builds FFmpeg once instead of
# twice (Hydra links only the release libraries in installed\x64-windows).
# Use it locally the same way: $env:VCPKG_OVERLAY_TRIPLETS = "<repo>\tools\vcpkg-triplets"
set(VCPKG_TARGET_ARCHITECTURE x64)
set(VCPKG_CRT_LINKAGE dynamic)
set(VCPKG_LIBRARY_LINKAGE dynamic)
set(VCPKG_BUILD_TYPE release)
