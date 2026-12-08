#!/bin/sh
# herdr entry point: stdlib-only Python, no venv needed at runtime.
exec python3 "$(cd "$(dirname "$0")" && pwd -P)/src/herdr_usage/usage.py" "$@"
