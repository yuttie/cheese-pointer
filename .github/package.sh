#!/usr/bin/env bash
# Packs the programs that the release workflow has built into the archives for the
# release page, along with the licences of everything that is compiled into them.
#
# Usage: package.sh PROGRAMS OUT
#   PROGRAMS has a directory program-TARGET for each target, with the program in it.
set -euo pipefail

programs=$(realpath "$1")
mkdir -p "$2"
out=$(realpath "$2")
cd "$(dirname "$0")/.."

version=$(cargo pkgid | sed 's/.*[#@]//')
rust=$(rustc --print sysroot)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Fills the directory $1 with what belongs to the program $3 for the target $2.
fill() {
    mkdir -p "$work/$1/licenses"
    install -m 755 "$programs/program-$2/$3" "$work/$1/"
    install -m 644 README.md LICENSE "$work/$1/"
    cargo about generate --locked --fail --target "$2" \
        --output-file "$work/$1/licenses/crates.txt" about.hbs
    install -m 644 "$rust/share/doc/rust/COPYRIGHT-library.html" \
        "$work/$1/licenses/rust-library.html"
}

linux=cheese-pointer-$version-linux-x86_64
fill "$linux" x86_64-unknown-linux-musl cheese-pointer
tar -C "$work" --owner=0 --group=0 -czf "$out/$linux.tar.gz" "$linux"

windows=cheese-pointer-$version-windows-x86_64
fill "$windows" x86_64-pc-windows-msvc cheese-pointer.exe
(cd "$work" && zip -qr "$out/$windows.zip" "$windows")
