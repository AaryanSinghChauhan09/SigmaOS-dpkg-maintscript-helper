#!/usr/bin/env bash
# SigmaOS interconnect hook for SigmaOS-dpkg-maintscript-helper.
set -euo pipefail
cmd="${1:-status}"
case "$cmd" in
  status) echo "dpkg-maintscript-helper: $(command -v dpkg-maintscript-helper || echo 'sigmaos build pending')" ;;
  *) echo "usage: tools-sigmaos.sh {status}" >&2; exit 2 ;;
esac
