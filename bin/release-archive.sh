#!/usr/bin/env bash
# Create a binary release archive or extract its executable for Linux packaging.
#
# pack runs a sirene binary for the man page and the shell completions the archive carries:
# BINARY itself, or SIRENE_DOCS_BIN when BINARY cannot run on this machine (a cross build).
set -euo pipefail
case "${1:-}" in
  pack)
    [ "$#" -eq 5 ] || { echo "usage: $0 pack VERSION TARGET BINARY OUTDIR" >&2; exit 2; }
    version=$2 target=$3 binary=$4 out=$5
    docs_bin=${SIRENE_DOCS_BIN:-$binary}
    mkdir -p "$out"
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    cp "$binary" "$work/sirene"
    cp LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES "$work/"
    mkdir "$work/completions"
    "$docs_bin" man > "$work/sirene.1"
    "$docs_bin" completions bash > "$work/completions/sirene.bash"
    "$docs_bin" completions zsh > "$work/completions/_sirene"
    "$docs_bin" completions fish > "$work/completions/sirene.fish"
    tar -czf "$out/sirene-${version}-${target}.tar.gz" -C "$work" sirene LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES sirene.1 completions
    ;;
  extract)
    [ "$#" -eq 3 ] || { echo "usage: $0 extract ARCHIVE OUTDIR" >&2; exit 2; }
    mkdir -p "$3"
    tar -xzf "$2" -C "$3" sirene
    ;;
  *) echo "usage: $0 {pack|extract} ..." >&2; exit 2 ;;
esac
