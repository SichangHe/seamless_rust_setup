#!/bin/sh
# Remove what install.sh added; leaves the rest of the config untouched. --purge also deletes the build caches.
set -eu
dir="${CARGO_HOME:-$HOME/.cargo}"
cfg="$dir/config.toml"
[ ! -x "$dir/seamless_rust_setup/shared-cache" ] || "$dir/seamless_rust_setup/shared-cache" off >/dev/null
rm -rf "$dir/seamless_rust_setup"
if [ "${1:-}" = --purge ]; then rm -rf "$dir/build"; echo "deleted $dir/build"; fi
[ -f "$cfg" ] && grep -qF '# >>> seamless_rust_setup >>>' "$cfg" || { echo "not installed"; exit 0; }
tmp="$cfg.tmp.$$"
sed '/^# >>> seamless_rust_setup >>>$/,/^# <<< seamless_rust_setup <<<$/d' "$cfg" > "$tmp"
if grep -q '[^[:space:]]' "$tmp"; then mv "$tmp" "$cfg"; else rm -f "$tmp" "$cfg"; fi
[ "${1:-}" = --purge ] && echo "removed from $cfg" || echo "removed from $cfg. build caches remain in $dir/build/; delete it to reclaim space"
