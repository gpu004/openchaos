#!/bin/sh
set -eu

exec python3 "$(dirname "$0")/gate_selftest.py" "$@"
