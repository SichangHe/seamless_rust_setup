#!/bin/sh
# Install the global Rust build settings into Cargo's user config, plus the wild linker for dev builds (Linux x86_64/aarch64).
# Re-running updates in place: usage times, logs and caches stay, and running builds see each file either old or new, never missing or half.
# Undo: ./uninstall.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
dir="${CARGO_HOME:-$HOME/.cargo}"
cfg="$dir/config.toml"
home="$dir/seamless_rust_setup"
begin='# >>> seamless_rust_setup >>>'
end='# <<< seamless_rust_setup <<<'
wild_version=0.10.0
mkdir -p "$home"
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
# the user's own part of the config
user_cfg="$work/user.toml"
[ ! -f "$cfg" ] || sed "/^$begin\$/,/^$end\$/d" "$cfg" >"$user_cfg"
for t in '\[build\]' '\[profile\.dev\]' '\[profile\.dev\.package\."\*"\]'; do
    if grep -q "^[[:space:]]*$t" "$user_cfg" 2>/dev/null; then
        echo "error: $cfg already has a $(echo "$t" | tr -d "\\\\") table; merge setup/config.toml by hand" >&2; exit 1
    fi
done
# Give file $2 the content of $1 in one step, unless they are equal. An existing file keeps its permissions.
put() { cmp -s "$1" "$2" || { if [ -e "$2" ]; then cp -p "$2" "$2.new.$$"; cat "$1" >"$2.new.$$"; else cp "$1" "$2.new.$$"; fi && mv "$2.new.$$" "$2"; }; }

# wild: pinned release, checksum-verified; reuse a matching `wild` on PATH. Any failure here only skips wild.
install_wild() {
    [ "$(uname -s)" = Linux ] || { echo "wild: skipped, not Linux" >&2; return 1; }
    arch="$(uname -m)"
    case "$arch" in x86_64|aarch64) ;; *) echo "wild: skipped, unsupported CPU $arch" >&2; return 1 ;; esac
    triple="$arch-unknown-linux-gnu"
    if grep -q "^[[:space:]]*\[target\.$triple\]" "$user_cfg" 2>/dev/null; then
        echo "wild: skipped, $cfg already has [target.$triple]; set \`linker = \"$home/linker\"\` by hand" >&2; return 1
    fi
    mkdir -p "$home/bin"
    found="$(command -v wild 2>/dev/null || true)"
    if "$home/bin/ld" --version 2>/dev/null | grep -q "^Wild $wild_version "; then :
    elif [ -n "$found" ] && "$found" --version 2>/dev/null | grep -q "^Wild $wild_version "; then
        put "$found" "$home/bin/ld"
    else
        tar="wild-linker-$wild_version-$triple.tar.gz"
        url="https://github.com/davidlattimore/wild/releases/download/$wild_version/$tar"
        { curl -fsSL "$url" -o "$work/$tar" || wget -q "$url" -O "$work/$tar"; } 2>/dev/null || { echo "wild: skipped, download failed ($url)" >&2; return 1; }
        want="$(grep " $tar\$" "$here/wild.sha256" | cut -d' ' -f1)"
        got="$(sha256sum "$work/$tar" | cut -d' ' -f1)"
        [ -n "$want" ] && [ "$want" = "$got" ] || { echo "wild: skipped, checksum mismatch for $tar" >&2; return 1; }
        tar -xzf "$work/$tar" -C "$work"
        chmod +x "$work/wild-linker-$wild_version-$triple/wild"; put "$work/wild-linker-$wild_version-$triple/wild" "$home/bin/ld"
    fi
    "$home/bin/ld" --version >/dev/null 2>&1 || { echo "wild: skipped, binary does not run" >&2; return 1; }
    put "$here/linker" "$home/linker"
    printf '\n[target.%s]\n# dev builds link with wild; release and any wild failure use the default linker\nlinker = "%s/linker"\n' "$triple" "$home"
}

cmp -s "$here/shared-cache" "$home/shared-cache" && cache_changed= || cache_changed=1
for f in cache-daemon shared-cache shrink gc rustc-wrapper; do put "$here/$f" "$home/$f"; done
wild_cfg="$(install_wild)" || wild_cfg=""
own="$(cat "$user_cfg" 2>/dev/null || true)" # without the blank lines at the end
{ [ -z "$own" ] || printf '%s\n\n' "$own"; echo "$begin"; sed "s|@home@|$home|" "$here/config.toml"; [ -z "$wild_cfg" ] || printf '%s\n' "$wild_cfg"; echo "$end"; } >"$work/config.toml"
[ ! -L "$cfg" ] || cfg="$(readlink -f "$cfg")"
put "$work/config.toml" "$cfg"
echo "installed into $cfg (needs Cargo >= 1.91 for build-dir; older Cargo ignores it with a warning)"
# a new version of that script may bring a new kache or new settings
[ -z "$cache_changed" ] || [ ! -f "$home/cache/on" ] || "$home/shared-cache" on "$(cat "$home/cache/on")" "$(sed -n 's/^local_max_size = "\(.*\)"/\1/p' "$home/cache/config.toml")"
