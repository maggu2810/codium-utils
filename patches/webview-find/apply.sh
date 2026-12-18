#!/usr/bin/env bash
# Makes Find work in VSCodium webviews (Markdown Preview, ...).
# Usage: apply.sh [--revert] <VSCodium directory>     e.g. apply.sh ~/bin/pkgs/vscodium
set -euo pipefail

action=apply
if [[ ${1:-} == --revert ]]; then action=revert; shift; fi
root=$(readlink -f "${1:?Usage: apply.sh [--revert] <VSCodium directory>}")
[[ -x $root/codium && -f $root/resources/app/out/main.js ]] || { echo "No VSCodium found in $root" >&2; exit 1; }

ELECTRON_RUN_AS_NODE=1 exec "$root/codium" "$(dirname "$(readlink -f "$0")")/patch.mjs" "$root/resources/app" "$action"
