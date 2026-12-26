#!/bin/sh
set -eu
if [ "$#" -ne 2 ]; then echo 'Usage: build-whisper.sh WHISPER_SOURCE BUILD_DIR' >&2; exit 2; fi
source_dir=$1
build_dir=$2
revision=$(git -C "$source_dir" rev-parse HEAD)
if [ "$revision" != f92e1e4d1056700c39d4e86c1140f0a088fe1ab6 ]; then echo 'Unexpected whisper.cpp revision' >&2; exit 2; fi
git -C "$source_dir" diff --quiet && git -C "$source_dir" diff --cached --quiet || { echo 'whisper.cpp has uncommitted changes' >&2; exit 2; }
cmake -S "$source_dir" -B "$build_dir" -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_DEPLOYMENT_TARGET=14.0 -DGGML_NATIVE=OFF -DGGML_METAL=ON -DWHISPER_COREML=OFF -DBUILD_SHARED_LIBS=ON -DGGML_CCACHE=OFF -DWHISPER_BUILD_TESTS=OFF
cmake --build "$build_dir" --target whisper-cli -j 4

# Build the Core ML encoder separately: loading it must never change GPU or CPU mode.
stage=$(mktemp -d "$build_dir/coreml.XXXXXX")
trap 'rm -rf "$stage"' EXIT
git -C "$source_dir" archive "$revision" -o "$(cd "$stage" && pwd)/source.tar"
mkdir "$stage/src"
tar -xf "$stage/source.tar" -C "$stage/src"
encoder="$stage/src/src/coreml/whisper-encoder.mm"
sed -i '' -e 's/config.computeUnits = MLComputeUnitsAll;/config.computeUnits = MLComputeUnitsCPUAndNeuralEngine;/' \
  -e '/memcpy(out, outCoreML.output.dataPointer/i\
        if (!outCoreML.output.dataPointer || !outCoreML.output.count) exit(EXIT_FAILURE);
' "$encoder"
grep -q '^    config.computeUnits = MLComputeUnitsCPUAndNeuralEngine;' "$encoder"
grep -q 'exit(EXIT_FAILURE)' "$encoder"
cmake -S "$stage/src" -B "$stage/build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_DEPLOYMENT_TARGET=14.0 \
  -DGGML_NATIVE=OFF -DGGML_METAL=OFF -DGGML_CCACHE=OFF -DWHISPER_BUILD_TESTS=OFF \
  -DWHISPER_COREML=ON -DWHISPER_COREML_ALLOW_FALLBACK=OFF -DBUILD_SHARED_LIBS=OFF
cmake --build "$stage/build" --target whisper-cli -j 4
cp "$stage/build/bin/whisper-cli" "$build_dir/bin/whisper-ane"
