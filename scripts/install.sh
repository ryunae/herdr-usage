#!/bin/sh
# herdr [[build]] hook. Produces target/release/herdr-usage.
#  1. cargo on PATH  -> build from source.
#  2. otherwise      -> download the prebuilt binary of the release pinned in
#                       scripts/checksums.txt and check its SHA-256 before using it.
set -eu
cd "$(dirname "$0")/.."
BIN=target/release/herdr-usage

if command -v cargo >/dev/null 2>&1 || [ -x "$HOME/.cargo/bin/cargo" ]; then
    CARGO=$(command -v cargo || echo "$HOME/.cargo/bin/cargo")
    echo "herdr-usage: building with cargo"
    exec "$CARGO" build --release --locked
fi

case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) TARGET=aarch64-apple-darwin ;;
    Darwin-x86_64) TARGET=x86_64-apple-darwin ;;
    Linux-aarch64 | Linux-arm64) TARGET=aarch64-unknown-linux-gnu ;;
    Linux-x86_64) TARGET=x86_64-unknown-linux-gnu ;;
    *) echo "herdr-usage: no prebuilt binary for $(uname -s) $(uname -m); install Rust (https://rustup.rs) and reinstall" >&2; exit 1 ;;
esac

VERSION=$(sed -n 's/^# version: *//p' scripts/checksums.txt)
ASSET="herdr-usage-v$VERSION-$TARGET.tar.gz"
WANT=$(awk -v a="$ASSET" '$2 == a { print $1 }' scripts/checksums.txt)
if [ -z "$VERSION" ] || [ -z "$WANT" ]; then
    echo "herdr-usage: no pinned prebuilt for $TARGET yet; install Rust (https://rustup.rs) and reinstall" >&2
    exit 1
fi

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
URL="https://github.com/ryunae/herdr-usage/releases/download/v$VERSION/$ASSET"
echo "herdr-usage: downloading $ASSET"
curl -fsSL --proto '=https' -o "$TMP/$ASSET" "$URL"
if command -v sha256sum >/dev/null 2>&1; then GOT=$(sha256sum "$TMP/$ASSET" | awk '{print $1}'); else GOT=$(shasum -a 256 "$TMP/$ASSET" | awk '{print $1}'); fi
if [ "$GOT" != "$WANT" ]; then
    echo "herdr-usage: SHA-256 mismatch for $ASSET (expected $WANT, got $GOT); not installing" >&2
    exit 1
fi
tar -xzf "$TMP/$ASSET" -C "$TMP"
mkdir -p target/release
mv "$TMP/herdr-usage" "$BIN"
chmod +x "$BIN"
echo "herdr-usage: installed prebuilt v$VERSION"
