#!/bin/sh
# Usage: build.sh LLAMA_RUNTIME_DIR LLAMA_HEADERS_DIR COMPILED_MODEL_DIR
set -eu
cd "$(dirname "$0")"
lib=$1
headers=$2
model=$3
check() {
    [ "$(shasum -a 256 "$model/$1" | cut -d ' ' -f1)" = "$2" ] || { echo "Unexpected AtlasANE file: $1" >&2; exit 1; }
}
check weights/weight.bin 06a56f0e01f156da25fcc3d0da324d1c4280f3feebd9fa8c82288b5b3133bad9
check model.mil cac6b2b38d9a9a7f95cd8d179524dc1103176038045f518017ffb884dd925e6c
check coremldata.bin b9293c163fd237c4156b8370efe690b912cb8006b7c8751195f5f49b1ca5698a
work=$(mktemp -d "$lib/.ane-build.XXXXXX")
trap 'rm -rf "$work"' EXIT
clang -O3 -mmacosx-version-min=15.0 -I"$headers" -c tokenizer.c -o "$work/tokenizer.o"
clang -O3 -mmacosx-version-min=15.0 -I"$headers" -c table.c -o "$work/table.o"
swiftc -target arm64-apple-macosx15.0 -O -module-cache-path "$work/cache" -import-objc-header native.h Native.swift "$work/tokenizer.o" "$work/table.o" -L"$lib" -lllama -lggml-base -Xlinker -rpath -Xlinker @executable_path -o "$work/atlas-ane"
ditto "$model" "$lib/AtlasANE.mlmodelc"
mv "$work/atlas-ane" "$lib/atlas-ane"
