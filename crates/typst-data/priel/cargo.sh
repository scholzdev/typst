#!/usr/bin/env bash
# Runs cargo with the real priel patched over this stand-in.
#
#   crates/typst-data/priel/cargo.sh <priel checkout> <cargo arguments>...
#   crates/typst-data/priel/cargo.sh ~/priel build -p typst-cli --features priel
#
# priel pins newer versions of some packages than Typst's Cargo.lock, so this
# first unlocks the ones that conflict. Cargo.lock then lists priel and its
# dependencies; restore it with `git checkout Cargo.lock` before committing.
set -euo pipefail

if [ $# -lt 2 ]; then
  sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'
  exit 2
fi

stub="$(cd "$(dirname "$0")" && pwd)"
priel="$(cd "$1" && pwd)/crates/priel"
shift
patch="patch.'file://$stub'.priel.path='$priel'"

unlock=(priel)
for _ in $(seq 1 100); do
  if out="$(cargo update --quiet --config "$patch" "${unlock[@]}" 2>&1)"; then
    break
  fi
  conflict="$(echo "$out" | sed -n 's/.*previously selected package `\([^ ]*\) v\([^ ]*\)`.*/\1@\2/p' | head -n 1)"
  if [ -z "$conflict" ]; then
    echo "$out" >&2
    exit 1
  fi
  unlock+=("$conflict")
done

exec cargo --config "$patch" "$@"
