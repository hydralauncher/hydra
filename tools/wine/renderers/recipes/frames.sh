# The frame record (README.md), which Wine's Mac driver loads when it is asked for.
stage_begin
mkdir -p "$STAGE/lib"
run build xcrun -sdk macosx clang -dynamiclib -O2 -Wall -Wextra -Wno-deprecated-declarations -fobjc-arc -arch arm64 \
  -mmacosx-version-min="$MACOSX_DEPLOYMENT_TARGET" -ffile-prefix-map="$HERE/=" \
  -framework AppKit -framework Metal -framework QuartzCore -framework IOKit -framework OpenGL \
  -install_name @rpath/libhydraframes.dylib "$HERE/frames/frames.m" -o "$STAGE/lib/libhydraframes.dylib"
strip -x "$STAGE/lib/libhydraframes.dylib"
license Hydra.txt "$HERE/../../../LICENSE"
stage_end
