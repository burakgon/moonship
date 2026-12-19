#!/bin/sh
# Builds moonship-hear, the helper that hears speech with a Whisper model
# on this computer (hear/moonship-hear.cpp over whisper.cpp; ADR-0045):
#
#   tools/hear.sh OUT                 # macOS arm64 with Metal, here
#   tools/hear.sh OUT linux-x86_64    # Linux, on the processor, with Zig
#   tools/hear.sh OUT linux-aarch64
#
# whisper.cpp is pinned to one release, its archive cached in
# target/whisper and checked by its SHA-256 (HEAR_ARCHIVE may name one
# already on this computer: it is checked the same way). It is built with
# the system's clang, or Zig's for Linux, from the list of its sources
# below, which belongs to that release alone: an archive of another
# release stops the build. No cmake.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
out=$1
target=${2:-macos-arm64}
release=v1.9.6
url="https://github.com/ggml-org/whisper.cpp/archive/refs/tags/$release.tar.gz"
hash=7ab15dc88022d2425ad94dcffd8abbf1b6d7018089b4e48d6b40780738e0b445
cache=$root/target/whisper
mkdir -p "$cache" "$out"
archive=${HEAR_ARCHIVE:-$cache/whisper.cpp-$release.tar.gz}
if [ ! -f "$archive" ]; then
    [ -z "${HEAR_ARCHIVE:-}" ] || { echo "No archive at $archive" >&2; exit 1; }
    curl --disable --fail --location --proto '=https' --proto-redir '=https' --retry 2 "$url" -o "$archive.part"
    mv "$archive.part" "$archive"
fi
echo "$hash  $archive" | shasum -a 256 -c - >/dev/null || {
    echo "$archive is not whisper.cpp $release: its SHA-256 is not $hash" >&2
    exit 1
}
stage=$(mktemp -d "$cache/build.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
tar -xzf "$archive" --strip-components 1 -C "$stage"
src=$stage
grep -q 'set(WHISPER_VERSION_PATCH 6)' "$src/CMakeLists.txt" && grep -q 'set(WHISPER_VERSION_MINOR 9)' "$src/CMakeLists.txt" || {
    echo "The archive does not say whisper.cpp $release: the list of sources here is that release's" >&2
    exit 1
}

# whisper.cpp v1.9.6: the sources its CMake builds for whisper, ggml's
# base, its processor backend and, on a Mac, Metal.
base="ggml/src/ggml.c ggml/src/ggml.cpp ggml/src/ggml-alloc.c ggml/src/ggml-backend.cpp
ggml/src/ggml-backend-meta.cpp ggml/src/ggml-opt.cpp ggml/src/ggml-threading.cpp
ggml/src/ggml-quants.c ggml/src/gguf.cpp ggml/src/ggml-backend-reg.cpp ggml/src/ggml-backend-dl.cpp"
cpu="ggml/src/ggml-cpu/ggml-cpu.c ggml/src/ggml-cpu/ggml-cpu.cpp ggml/src/ggml-cpu/repack.cpp
ggml/src/ggml-cpu/hbm.cpp ggml/src/ggml-cpu/quants.c ggml/src/ggml-cpu/traits.cpp
ggml/src/ggml-cpu/amx/amx.cpp ggml/src/ggml-cpu/amx/mmq.cpp ggml/src/ggml-cpu/tiled/tiled.cpp
ggml/src/ggml-cpu/tiled/tiled-kernel.cpp ggml/src/ggml-cpu/binary-ops.cpp
ggml/src/ggml-cpu/unary-ops.cpp ggml/src/ggml-cpu/vec.cpp ggml/src/ggml-cpu/ops.cpp
ggml/src/ggml-cpu/llamafile/sgemm.cpp"
arm="ggml/src/ggml-cpu/arch/arm/quants.c ggml/src/ggml-cpu/arch/arm/repack.cpp"
x86="ggml/src/ggml-cpu/arch/x86/quants.c ggml/src/ggml-cpu/arch/x86/repack.cpp"
metal="ggml/src/ggml-metal/ggml-metal.cpp ggml/src/ggml-metal/ggml-metal-device.m
ggml/src/ggml-metal/ggml-metal-device.cpp ggml/src/ggml-metal/ggml-metal-common.cpp
ggml/src/ggml-metal/ggml-metal-context.m ggml/src/ggml-metal/ggml-metal-fusion.cpp
ggml/src/ggml-metal/ggml-metal-ops.cpp ggml/src/ggml-metal/ggml-metal-tuning.cpp"
kernels="fa_aux fa_f16 fa_f32 fa_q4_0 fa_q4_1 fa_q5_0 fa_q5_1 fa_q8_0 fa_tensor fa_vec_f16
fa_vec_f32 fa_vec_q4_0 fa_vec_q4_1 fa_vec_q5_0 fa_vec_q5_1 fa_vec_q8_0 mul_mv mul_mv_mma mul_mm
quantize softmax norm unary binbcast reduce tri ssm wkv gated_delta_net solve_tri rope conv
upscale argsort pool misc"
whisper="src/whisper.cpp src/aneforge/whisper-aneforge.cpp"

mkdir -p "$stage/gen"
printf '#pragma once\n#define GGML_VERSION "1.0.0"\n#define GGML_COMMIT "whisper.cpp-%s"\n' "$release" > "$stage/gen/ggml-version.h"
defines="-DNDEBUG -DGGML_USE_CPU -DGGML_USE_LLAMAFILE -DGGML_SCHED_MAX_COPIES=4 -DWHISPER_VERSION=\"${release#v}\""
include="-I$src/ggml/include -I$src/ggml/src -I$src/ggml/src/ggml-cpu -I$src/include -I$src/src -I$stage/gen"
case $target in
macos-arm64)
    [ "$(uname -sm)" = 'Darwin arm64' ] || { echo 'macos-arm64 is built on an Apple silicon Mac' >&2; exit 1; }
    cc="xcrun clang"; cxx="xcrun clang++"
    flags="-arch arm64 -mmacosx-version-min=26.0 -mcpu=apple-m1"
    defines="$defines -D_DARWIN_C_SOURCE -DGGML_USE_METAL -DGGML_METAL_EMBED_LIBRARY -DGGML_USE_ACCELERATE -DACCELERATE_NEW_LAPACK -DACCELERATE_LAPACK_ILP64"
    sources="$base $cpu $arm $metal $whisper"
    libs="-framework Foundation -framework Metal -framework MetalKit -framework Accelerate"
    ;;
linux-x86_64|linux-aarch64)
    arch=${target#linux-}
    command -v zig >/dev/null || { echo "Zig builds the Linux helpers: none on PATH" >&2; exit 1; }
    # glibc 2.28, as the Linux package's oldest computers have.
    cc="zig cc -target $arch-linux-gnu.2.28"; cxx="zig c++ -target $arch-linux-gnu.2.28"
    if [ "$arch" = x86_64 ]; then
        # AVX2 and FMA, which processors since 2013 have: without them
        # Whisper on the processor is too slow to be of use. One without
        # them stops the helper at once, and the Core says why.
        flags="-mcpu=x86_64_v3"; sources="$base $cpu $x86 $whisper"
    else
        flags="-mcpu=generic+v8_2a+dotprod+fullfp16"; sources="$base $cpu $arm $whisper"
    fi
    defines="$defines -D_GNU_SOURCE -D_XOPEN_SOURCE=600"
    libs="-lpthread -lm -ldl -s"
    ;;
*) echo "No target $target: macos-arm64, linux-x86_64 or linux-aarch64" >&2; exit 1 ;;
esac

# Metal's kernels, each joined with the headers it includes and carried
# in the program as its own symbols, as whisper.cpp's CMake makes them.
objects=""
if [ "$target" = macos-arm64 ]; then
    k=$src/ggml/src/ggml-metal/kernels
    for kind in $kernels; do
        headers="$k/common.h"
        grep -q '#include "dequantize.h"' "$k/$kind.metal" && headers="$headers $k/dequantize.h"
        grep -q '#include "quantize.h"' "$k/$kind.metal" && headers="$headers $k/quantize.h"
        grep -q '#include "fa_common.metal"' "$k/$kind.metal" && headers="$headers $k/fa_common.metal"
        grep -q '#include "fa_vec_common.metal"' "$k/$kind.metal" && headers="$headers $k/fa_vec_common.metal"
        embed=$stage/gen/embed-$kind.metal
        # shellcheck disable=SC2086
        cat $headers "$k/$kind.metal" |
            sed -e '/#include "common.h"/d' -e '/#include "dequantize.h"/d' -e '/#include "quantize.h"/d' \
                -e '/#include "fa_common.metal"/d' -e '/#include "fa_vec_common.metal"/d' -e '/#pragma once/d' |
            sed -e "/__embed_ggml-common.h__/r $src/ggml/src/ggml-common.h" -e '/__embed_ggml-common.h__/d' |
            sed -e "/#include \"ggml-metal-impl.h\"/r $src/ggml/src/ggml-metal/ggml-metal-impl.h" -e '/#include "ggml-metal-impl.h"/d' > "$embed"
        printf '.section __DATA,__ggml_metallib\n.globl _ggml_metallib_%s_start\n_ggml_metallib_%s_start:\n.incbin "%s"\n.globl _ggml_metallib_%s_end\n_ggml_metallib_%s_end:\n' \
            "$kind" "$kind" "$embed" "$kind" "$kind" > "$stage/gen/embed-$kind.s"
        $cc $flags -c "$stage/gen/embed-$kind.s" -o "$stage/gen/embed-$kind.o"
        objects="$objects $stage/gen/embed-$kind.o"
    done
fi

# Each source on its own, as many at once as there are processors.
jobs=$(sysctl -n hw.ncpu 2>/dev/null || nproc)
for file in $sources "$root/hear/moonship-hear.cpp"; do
    echo "$file"
done | sed "s|^ggml/|$src/ggml/|; s|^src/|$src/src/|" > "$stage/list"
export cc cxx flags defines include stage
# shellcheck disable=SC2016
xargs -P "$jobs" -n 1 sh -ec '
    file=$1; object=$stage/obj/$(echo "$file" | tr / _).o; mkdir -p "$stage/obj"
    case $file in
    *.c) $cc $flags -O3 -std=c11 -fPIC $defines $include -c "$file" -o "$object" ;;
    *.m) $cc $flags -O3 -fPIC $defines $include -c "$file" -o "$object" ;;
    *) $cxx $flags -O3 -std=c++17 -fPIC $defines $include -c "$file" -o "$object" ;;
    esac' sh < "$stage/list"
objects="$objects $(ls "$stage"/obj/*.o | tr '\n' ' ')"
# shellcheck disable=SC2086
$cxx $flags -o "$out/moonship-hear" $objects $libs
# Zig links its own libc++ in, so on Linux the helper needs only glibc.
[ "$target" != macos-arm64 ] || strip -x "$out/moonship-hear"
# Its notice, for the bundle's Resources and the Linux package.
{
    printf 'moonship-hear is built from whisper.cpp %s and the ggml library in it:

' "$release"
    cat "$src/LICENSE"
    printf '
The models a person downloads with it are OpenAI'"'"'s Whisper (MIT License, Copyright (c) 2022 OpenAI),
converted by the whisper.cpp project, and Silero VAD (MIT License, Copyright (c) 2020-present Silero Team).
'
} > "$out/LICENSE-whisper.cpp.txt"
ls -l "$out/moonship-hear"
