#!/bin/bash
# Decodes generated films and sounds through Windows' own interfaces, from i386, x86_64 and arm64 programs, and compares
# every frame and the sound with what another FFmpeg on this Mac makes of the same file. No window, no sound.
#
# Needs an ffmpeg with encoders (brew install ffmpeg) to make the files. It is not part of the runtime.
# `formats` and `play` also need a sound output that runs: on a locked Mac with its lid closed the built-in speakers
# never ask for sound, so films on them do not end.
# MEDIA_DUMP=Z:file makes the test program write its tenth frame there.
# Usage: test-media.sh [step...]   (files prefix formats play damaged refuse ends repeats loops sessions shutdown memory cost replace; default: all)
. "$(dirname "$0")/lib.sh"

export WINEPREFIX="${HYDRA_WINE_TEST_PREFIX:-$BUILD/prefix/media}"
export WINEDEBUG="${WINEDEBUG:--all}" WINEDLLOVERRIDES="${WINEDLLOVERRIDES:-mscoree,mshtml=}" HYDRA_WINE_NO_WINDOWS=1
no_windows
WINE=$OUT/bin/wine
BIN=$BUILD/tests
F=$BIN/media
FFMPEG=${FFMPEG:-$(command -v ffmpeg)} || die "ffmpeg is needed to make the test files"
archs=(aarch64 x86_64); ! grep -q '^signing=profile' "$OUT/BUILDINFO" || archs+=(i686)
[ -z "${ARCHS:-}" ] || read -ra archs <<<"$ARCHS"
failed=()
mkdir -p "$F"
trap '"$OUT/bin/wineserver" -k 2>/dev/null || true' EXIT

for arch in aarch64 x86_64 i686; do
  [ "$BIN/film-$arch.exe" -nt "$HERE/tests/media.cpp" ] || "$LLVM_MINGW/bin/$arch-w64-mingw32-clang++" -O2 -w -static \
    -o "$BIN/film-$arch.exe" "$HERE/tests/media.cpp" -lole32 -loleaut32 -lstrmiids -lmfplat -lmfreadwrite -lmfuuid -lmsacm32 -lxaudio2_8 -lpsapi -luuid
  [ "$BIN/session-$arch.exe" -nt "$HERE/tests/session.cpp" ] || "$LLVM_MINGW/bin/$arch-w64-mingw32-clang++" -O2 -w -static \
    -o "$BIN/session-$arch.exe" "$HERE/tests/session.cpp" -lole32 -lmfplat -lmf -lmfuuid -luuid
done

ff() { "$FFMPEG" -hide_banner -loglevel error -nostdin -y "$@"; }

# make <file> <seconds> <size> <encoder options...>, and its reference
make_file() {
  local file=$F/$1 seconds=$2 size=$3; shift 3
  [ ! -f "$file" ] || return 0
  ff -f lavfi -i "testsrc2=s=$size:r=25:d=$seconds,gblur=1.5" \
     -f lavfi -i "aevalsrc='0.4*sin(2*PI*(200*t+300*t*t))|0.4*sin(2*PI*(900*t+150*t*t))':s=44100:d=$seconds" "$@" "$file.part.${file##*.}"
  if [ "$size" = 320x240 ]; then
    ff -i "$file.part.${file##*.}" -map 0:v -fps_mode passthrough -sws_flags accurate_rnd+full_chroma_int+bilinear -pix_fmt bgr0 -f rawvideo "$file.bgrx" 2>/dev/null || rm -f "$file.bgrx"
    ff -i "$file.part.${file##*.}" -map 0:a -f s16le "$file.s16" 2>/dev/null || rm -f "$file.s16"
  fi
  mv "$file.part.${file##*.}" "$file"
}

files() {
  local small=320x240
  make_file mpeg1.mpg 3 $small -c:v mpeg1video -b:v 2M -c:a mp2 -b:a 192k -f mpeg
  make_file wmv1.wmv 3 $small -c:v wmv1 -b:v 2M -c:a wmav1 -b:a 128k
  make_file wmv2.wmv 3 $small -c:v wmv2 -b:v 2M -c:a wmav2 -b:a 128k
  make_file wma.wma 5 $small -vn -c:a wmav2 -b:a 128k -f asf
  make_file h264.mp4 3 $small -c:v libx264 -bf 2 -pix_fmt yuv420p -b:v 2M -c:a aac -b:a 128k
  make_file h264-baseline.mp4 3 $small -c:v libx264 -profile:v baseline -pix_fmt yuv420p -b:v 2M -c:a aac -b:a 128k
  make_file aac.m4a 5 $small -vn -c:a aac -b:a 128k
  make_file mp3.mp3 5 $small -vn -c:a libmp3lame -b:a 128k -write_xing 0 -id3v2_version 0
  make_file cinepak.avi 1 $small -c:v cinepak -q:v 1 -c:a adpcm_ms
  make_file msmpeg4.avi 3 $small -c:v msmpeg4 -b:v 2M -c:a libmp3lame
  make_file mpeg4.avi 3 $small -c:v mpeg4 -vtag XVID -b:v 2M -c:a libmp3lame
  make_file mjpeg.avi 1 $small -c:v mjpeg -pix_fmt yuvj420p -q:v 2 -c:a pcm_s16le
  make_file wma.wav 3 $small -vn -c:a wmav2 -b:a 128k -f wav
  make_file cost-h264.mp4 20 1920x1080 -c:v libx264 -preset fast -pix_fmt yuv420p -b:v 8M -c:a aac
  make_file cost-mpeg1.mpg 20 640x480 -c:v mpeg1video -b:v 3M -c:a mp2 -f mpeg
  make_file cost-wmv2.wmv 20 1280x720 -c:v wmv2 -b:v 5M -c:a wmav2
  make_file memory.wmv 10 1920x1080 -c:v wmv2 -b:v 8M -c:a wmav2
  make_file loading.mp4 1 640x360 -c:v libx264 -pix_fmt yuv420p -c:a aac
  make_file loading-silent.mp4 1 640x360 -an -c:v libx264 -pix_fmt yuv420p
  ls "$F" | grep -cv '\.bgrx$\|\.s16$'
}

prefix() {
  rm -rf "$WINEPREFIX"; mkdir -p "$(dirname "$WINEPREFIX")"
  limit 240 "$WINE" wineboot -i 2>/dev/null || true
  "$WINE" reg add 'HKCU\Software\Wine\Drivers' /v Graphics /d null /f >/dev/null 2>&1
  "$OUT/bin/wineserver" -k; "$OUT/bin/wineserver" -w
  [ -f "$WINEPREFIX/drive_c/windows/system32/winegstreamer.dll" ]
}

# GLib prints "CRITICAL" when a library is used wrongly, such as an object that is released twice: exit code 9.
media() {
  local arch=$1 rc=0; shift
  limit "${LIMIT:-90}" "$WINE" "$BIN/film-$arch.exe" "$@" >"$BIN/media.log" 2>&1 || rc=$?
  tr -d '\r' <"$BIN/media.log"
  ! grep -qE 'CRITICAL|GLib.*WARNING|GStreamer.*WARNING' "$BIN/media.log" || rc=9
  return $rc
}
ref() { [ -f "$F/$1" ] && printf 'Z:%s' "$F/$1" || true; }

# <interface> <file>
cases="dshow mpeg1.mpg
dshow msmpeg4.avi
dshow mpeg4.avi
dshow cinepak.avi
dshow mjpeg.avi
dshow mp3.mp3
dshow wmv2.wmv
wmsync wma.wma
wmsync wmv1.wmv
wmsync wmv2.wmv
wmsync mpeg1.mpg
mf h264.mp4
mfrgb h264.mp4
mfrgb h264-baseline.mp4
mf aac.m4a
mf mp3.mp3
mf wma.wma
mfrgb wmv1.wmv
mfrgb wmv2.wmv
acm mp3.mp3
xaudio wma.wav"

formats() {
  local arch api file bad=0 out rc
  for arch in "${archs[@]}"; do while read -r api file; do
    rc=0; out=$(media "$arch" "$api" "Z:$F/$file" "$(ref "$file.bgrx")" "$(ref "$file.s16")") || rc=$?
    # A runtime without these codecs has to refuse them: exit code 2, not a crash or a hang.
    if [[ $file = wm* ]] && grep -q '^gstreamer=.*windows codecs 0' "$OUT/BUILDINFO"; then
      if [ $rc = 2 ]; then rc=0; printf 'refused: '; else rc=99; fi
    fi
    printf '%-8s %-7s %-18s %s\n' "$arch" "$api" "$file" "$([ $rc = 0 ] && echo ok || echo "FAIL ($rc)")"
    if [ $rc != 0 ] || [ "${VERBOSE:-}" ]; then sed 's/^/    /' <<<"$out"; fi
    [ $rc = 0 ] || bad=$((bad + 1))
  done <<<"$cases"; done
  echo "$bad failed"; [ $bad = 0 ]
}

make_damaged() {
  local file
  for file in mpeg1.mpg wmv2.wmv wma.wma h264.mp4 mp3.mp3 msmpeg4.avi; do
    perl -e '
      my ($in, $ext) = @ARGV; local $/; open F, "<:raw", $in; my $d = <F>; my $n = length $d; srand 7;
      sub out { open O, ">:raw", "$in.$_[0].$ext"; print O $_[1]; close O }
      out("cut", substr $d, 0, $n * 0.6); out("head", substr $d, 0, 100); out("empty", "");
      out("noise", join "", map chr int rand 256, 1 .. 65536);
      for my $k (1 .. 4) { my $e = $d; substr($e, int rand $n, 1) = chr int rand 256 for 1 .. 30 * $k; out("bytes$k", $e) }
      my $h = $d; substr($h, 16 + int rand 2000, 1) = chr int rand 256 for 1 .. 20; out("start", $h);
      my $z = $d; substr($z, $n / 3, 20000) = "\0" x 20000; out("zeros", substr $z, 0, $n);' "$F/$file" "${file##*.}"
  done
}

audio_driver() {
  if [ "$1" ]; then "$WINE" reg delete 'HKCU\Software\Wine\Drivers' /v Audio /f >/dev/null 2>&1 || true
  else "$WINE" reg add 'HKCU\Software\Wine\Drivers' /v Audio /d '' /f >/dev/null 2>&1; fi
}

# As an old game plays its intro: films one after the other, stopped early, broken ones, with and without a sound device.
play() {
  local arch bad=0 device list=("Z:$F/mpeg1.mpg" "Z:$F/mpeg1.mpg" "Z:$F/wmv2.wmv" "Z:$F/msmpeg4.avi")
  local broken=("Z:$F/mpeg1.mpg.cut.mpg" "Z:$F/mpeg1.mpg.head.mpg" "Z:$F/mpeg1.mpg.empty.mpg" "Z:$F/mpeg1.mpg.noise.mpg" "Z:$F/none.mpg" "Z:$F/mpeg1.mpg")
  make_damaged
  for device in "" coreaudio; do
    audio_driver "$device"
    for arch in "${archs[@]}"; do
      echo "$arch, ${device:-no} sound device"
      media "$arch" play 0 "${list[@]}" || { bad=$((bad + 1)); echo "FAIL"; }
      media "$arch" play 400 "${list[@]}" "${list[@]}" || { bad=$((bad + 1)); echo "FAIL"; }
      media "$arch" play 0 "${broken[@]}" || { bad=$((bad + 1)); echo "FAIL"; }
    done
  done
  [ $bad = 0 ]
}

# Any answer is fine, a crash or a hang is not.
damaged() {
  local arch api file how bad=0 n=0 rc
  make_damaged
  for arch in "${archs[@]}"; do for file in mpeg1.mpg wmv2.wmv wma.wma h264.mp4 mp3.mp3 msmpeg4.avi; do
    case $file in *.wm?) apis="wmsync mf dshow" ;; *.mp4) apis="mf mfrgb dshow" ;; *.mp3) apis="acm dshow mf" ;; *) apis="dshow wmsync" ;; esac
    for how in cut head empty noise bytes1 bytes2 bytes3 bytes4 start zeros; do for api in $apis; do
      n=$((n + 1)) rc=0; LIMIT=40 media "$arch" "$api" "Z:$F/$file.$how.${file##*.}" >"$BIN/damaged.log" || rc=$?
      case $rc in 0 | 2 | 3) ;; *) bad=$((bad + 1)); echo "$arch $api $file $how: exit code $rc"; tail -3 "$BIN/damaged.log" | cut -c1-200 ;; esac
      ! grep -q 'did not end' "$BIN/damaged.log" || { bad=$((bad + 1)); echo "$arch $api $file $how: did not end"; }
    done; done
  done; done
  echo "$n files, $bad crashed or hung"; [ $bad = 0 ]
}

# A decoder that can't read a sample must not keep the buffer it took for the result.
refuse() {
  local arch file bad=0
  for arch in "${archs[@]}"; do for file in mpeg1.mpg; do
    printf '%-8s %-10s ' "$arch" "$file"; media "$arch" refuse "Z:$F/$file" || { bad=$((bad + 1)); echo "FAIL"; }
  done; done
  [ $bad = 0 ]
}

# A callback that still runs must not keep MFShutdown from returning. The program stops itself after 15 s.
shutdown() {
  local arch bad=0
  for arch in "${archs[@]}"; do printf '%-8s ' "$arch"; media "$arch" shutdown 50 || bad=$((bad + 1)); done
  [ $bad = 0 ]
}

# A slow program must not make a film pile up in memory.
memory() {
  local arch c peak bad=0
  for arch in "${archs[@]}"; do for c in "wmsync memory.wmv" "mf memory.wmv" "dshow memory.wmv"; do
    peak=$(MEDIA_DELAY=40 LIMIT=170 media "$arch" "${c% *}" "Z:$F/${c#* }" | sed -n 's/.*peak \([0-9]*\) MB.*/\1/p')
    printf '%-8s %-20s peak %s MB\n' "$arch" "$c" "$peak"; [ "${peak:-9999}" -lt 400 ] || { bad=$((bad + 1)); echo FAIL; }
  done; done
  [ $bad = 0 ]
}

# Films that end, many at once: a program that stops the graph on the end event must not meet the streaming thread half way.
ends() {
  local arch c w bad=0
  for arch in "${archs[@]}"; do for c in "dshow mp3.mp3" "dshow mpeg1.mpg" "dshow wmv2.wmv"; do
    rm -f "$BIN"/ends.*
    for w in 1 2 3 4 5 6 7 8; do (
      for ((i = 0; i < ${ENDS:-40}; i++)); do
        limit 30 "$WINE" "$BIN/film-$arch.exe" "${c% *}" "Z:$F/${c#* }" >"$BIN/ends.$w.log" 2>&1 || { echo "run $i: exit code $?" >"$BIN/ends.$w.bad"; break; }
      done) & done; wait
    if ls "$BIN"/ends.*.bad >/dev/null 2>&1; then echo "$arch $c: FAIL"; cat "$BIN"/ends.*.bad; bad=$((bad + 1)); else echo "$arch $c: ok"; fi
  done; done
  [ $bad = 0 ]
}

# A player seeks to the start before it plays, and no frame from before that may come after it.
repeats() {
  local arch bad=0
  for arch in "${archs[@]}"; do
    printf '%-8s ' "$arch"; LIMIT=400 media "$arch" again "${REPEATS:-150}" mf "Z:$F/h264.mp4" || { bad=$((bad + 1)); echo "FAIL"; }
  done
  [ $bad = 0 ]
}

loops() {
  local arch c bad=0
  for arch in "${archs[@]}"; do for c in "dshow mpeg1.mpg" "wmsync wma.wma" "wmsync wmv2.wmv" "mfrgb h264.mp4" "mf aac.m4a" "dshow mp3.mp3"; do
    printf '%-8s %-18s ' "$arch" "$c"; LIMIT=400 media "$arch" loop "${LOOPS:-200}" "${c% *}" "Z:$F/${c#* }" || { bad=$((bad + 1)); echo "FAIL"; }
  done; done
  [ $bad = 0 ]
}

cost() {
  local arch c
  for arch in "${archs[@]}"; do for c in "dshow cost-mpeg1.mpg" "wmsync cost-wmv2.wmv" "mf cost-h264.mp4" "mfrgb cost-h264.mp4"; do
    printf '%-8s %-24s ' "$arch" "$c"; media "$arch" "${c% *}" "Z:$F/${c#* }" | grep '^CPU' || return 1
  done; done
}

# As the film of a loading screen: with and without sound, ended in every way, also with many commands at once.
sessions() {
  local arch file bad=0 out rc
  for arch in "${archs[@]}"; do for file in loading loading-silent; do
    rc=0; out=$(limit 400 "$WINE" "$BIN/session-$arch.exe" "${SESSIONS:-44}" 1 "Z:$F/$file.mp4" 2>&1 | tr -d '\r'; exit "${PIPESTATUS[0]}") || rc=$?
    printf '%-8s %-16s ' "$arch" "$file"; printf '%s\n' "$out"; [ $rc = 0 ] || { bad=$((bad + 1)); echo "FAIL ($rc)"; }
  done; done
  [ $bad = 0 ]
}

# The LGPL's point: whoever has the runtime can put in a library of their own.
replace() {
  local lib=$OUT/lib/external/libgstmedia.1.dylib rc=0
  cp "$lib" "$BIN/libgstmedia.kept"
  cp "$DEPS/lib/libgstmedia.1.dylib" "$BIN/libgstmedia.other"; strip -S "$BIN/libgstmedia.other" 2>/dev/null
  codesign -f -s - -i someone.else "$BIN/libgstmedia.other" 2>/dev/null
  cp "$BIN/libgstmedia.other" "$lib.new"; mv -f "$lib.new" "$lib"
  "$OUT/bin/wineserver" -k 2>/dev/null; "$OUT/bin/wineserver" -w
  for arch in "${archs[@]}"; do media "$arch" dshow "Z:$F/mpeg1.mpg" "$(ref mpeg1.mpg.bgrx)" "$(ref mpeg1.mpg.s16)" | grep PSNR || rc=1; done
  codesign -d -v "$lib" 2>&1 | grep Identifier
  cp "$BIN/libgstmedia.kept" "$lib.new"; mv -f "$lib.new" "$lib"
  return $rc
}

(($#)) || set -- files prefix formats play damaged refuse ends repeats loops sessions shutdown memory cost replace
for step; do
  printf '\n=== %s\n' "$step"
  if "$step"; then echo "=== $step: PASS"; else echo "=== $step: FAIL"; failed+=("$step"); fi
done
((${#failed[@]} == 0)) || die "failed: ${failed[*]}"
