#!/bin/sh
set -eu

exec python3 "$(dirname "$0")/lint_arch.py"
