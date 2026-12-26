#!/bin/sh
set -eu
[ "$#" -eq 2 ] || { echo "Usage: build-whisperkit.sh WHISPERKIT_SOURCE WHISPER_BUILD_BIN" >&2; exit 2; }
src=$(cd "$1" && pwd)
out=$(cd "$2" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
rev=65e902c3126d23ee1c0bfe1bbecea5216b108a68
[ "$(git -C "$src" rev-parse HEAD)" = "$rev" ] || { echo "Unexpected WhisperKit revision" >&2; exit 2; }
stage=$(mktemp -d "$out/.whisperkit.XXXXXX")
trap 'rm -rf "$stage"' EXIT
git -C "$src" archive -o "$stage/source.tar" "$rev" LICENSE Sources/ArgmaxCore Sources/WhisperKit
cd "$stage"
tar xf source.tar
# Upstream otherwise falls back to a Hub request if local tokenizer parsing fails.
python3 - <<'PY'
from pathlib import Path
p=Path("Sources/WhisperKit/Utilities/ModelUtilities.swift")
s=p.read_text()
a=s.index("        let tokenizerName = tokenizerNameForVariant(pretrained)")
b=s.index("\n    }",a)
p.write_text(s[:a]+"""        guard let folder = tokenizerFolder else { throw WhisperError.tokenizerUnavailable() }
        let wrapper = try await AutoTokenizerWrapper.from(modelFolder: folder)
        return WhisperTokenizerWrapper(tokenizer: wrapper, at: folder)"""+s[b:])
PY
# Avoid resolving dependencies of unrelated upstream CLI and server targets.
cat > Package.swift <<'SWIFT'
// swift-tools-version: 5.10
import PackageDescription
let package = Package(name: "AtlasVoice", platforms: [.macOS(.v14)], targets: [
    .target(name: "ArgmaxCore"),
    .target(name: "WhisperKit", dependencies: ["ArgmaxCore"]),
    .executableTarget(name: "atlas-whisperkit", dependencies: ["WhisperKit"])
])
SWIFT
mkdir Sources/atlas-whisperkit
cp "$here/whisperkit/Worker.swift" Sources/atlas-whisperkit/
swift build -c release
cp "$(swift build -c release --show-bin-path)/atlas-whisperkit" "$out/"
cp LICENSE "$out/WhisperKit-LICENSE.txt"
