#!/bin/sh
# Entry point for herdr panes and the tab bar (`sh run.sh line`).
ROOT="$(cd "$(dirname "$0")" && pwd -P)"
BIN="$ROOT/target/release/herdr-usage"
if [ ! -x "$BIN" ]; then
    echo "herdr-usage not built (run scripts/install.sh)"
    exit 1
fi
exec "$BIN" "$@"
