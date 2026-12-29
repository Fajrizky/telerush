#!/bin/sh
set -eu
cd "$(dirname "$0")"
export BLOOD_DB="$PWD/.cache/db"
export BLOOD_PKG_CACHE="$PWD/.cache/pkgs"
export BLOOD_TOOLCHAIN=local
export GIT_TERMINAL_PROMPT=0
cd app
exec ../.cache/blood "$@"
