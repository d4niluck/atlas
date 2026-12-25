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
check weights/weight.bin 9e877ec058198730ab8656ff6006c782e333f0fd12a8cf2cdc99c94d97b7c009
check model.mil aa875bc652c3b3d4f2ca068efd813c7ac10453381e966d20d9df1985ae5a0617
check coremldata.bin 835e9051c174ce6f6eafb1551500b5e835aaf72d84079fbaaf8dc2a21b3e98ea
work=$(mktemp -d "$lib/.ane-build.XXXXXX")
trap 'rm -rf "$work"' EXIT
clang -O3 -mmacosx-version-min=15.0 -I"$headers" -c tokenizer.c -o "$work/tokenizer.o"
clang -O3 -mmacosx-version-min=15.0 -I"$headers" -c table.c -o "$work/table.o"
swiftc -target arm64-apple-macosx15.0 -O -module-cache-path "$work/cache" -import-objc-header native.h Native.swift "$work/tokenizer.o" "$work/table.o" -L"$lib" -lllama -lggml-base -Xlinker -rpath -Xlinker @executable_path -o "$work/atlas-ane"
ditto "$model" "$lib/AtlasANE.mlmodelc"
mv "$work/atlas-ane" "$lib/atlas-ane"
