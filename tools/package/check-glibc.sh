#!/usr/bin/env bash
set -euo pipefail

LIBRARY=${1:?usage: check-glibc.sh <library> <newest allowed glibc version>}
LIMIT=${2:?usage: check-glibc.sh <library> <newest allowed glibc version>}

symbols=$(objdump -T "$LIBRARY")
newest=$(printf '%s\n' "$symbols" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -1 || true)
if [ -n "$newest" ] && [ "$(printf '%s\n%s\n' "$newest" "$LIMIT" | sort -V | tail -1)" != "$LIMIT" ]; then
  echo "$LIBRARY needs glibc $newest, more than the $LIMIT it must load with" >&2
  exit 1
fi
echo "$LIBRARY needs glibc ${newest:-nothing newer than the base} at most"
