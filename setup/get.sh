#!/bin/sh
# One-command install/removal of the global Rust build settings.
#   install:  curl -fsSL https://raw.githubusercontent.com/SichangHe/seamless_rust_setup/main/setup/get.sh | sh
#   remove:   curl -fsSL https://raw.githubusercontent.com/SichangHe/seamless_rust_setup/main/setup/get.sh | sh -s uninstall
#   remove and delete build caches: ... | sh -s uninstall --purge
# SEAMLESS_RUST_SETUP_SRC overrides the source: a .tar.gz URL or a local checkout directory.
set -eu
action="${1:-install}"; [ $# -eq 0 ] || shift
case "$action" in install|uninstall) ;; *) echo "usage: get.sh [install|uninstall [--purge]]" >&2; exit 2 ;; esac
src="${SEAMLESS_RUST_SETUP_SRC:-https://github.com/SichangHe/seamless_rust_setup/archive/refs/heads/main.tar.gz}"
if [ -d "$src" ]; then
    exec sh "$src/setup/$action.sh" "$@"
fi
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
{ curl -fsSL "$src" -o "$tmp/src.tar.gz" || wget -q "$src" -O "$tmp/src.tar.gz"; } || { echo "error: download failed: $src" >&2; exit 1; }
tar -xzf "$tmp/src.tar.gz" -C "$tmp"
sh "$tmp"/*/setup/"$action.sh" "$@"
