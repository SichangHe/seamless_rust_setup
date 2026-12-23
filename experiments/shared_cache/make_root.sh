#!/bin/bash
# Usage: make_root.sh DIR PACKAGE...   Unpack Ubuntu packages and everything they need into DIR/root, without root rights.
# The versions are those in this machine's apt lists; DIR/packages.txt records them with their checksums.
set -eu
dir="$1"; shift
mkdir -p "$dir/debs" "$dir/root/usr/"{bin,sbin,lib,lib64}
for d in bin sbin lib lib64; do ln -sfn "usr/$d" "$dir/root/$d"; done
: >"$dir/no_status"
apt-get -o Dir::State::status="$dir/no_status" -o Debug::NoLocking=1 -o Acquire::ForceHash=sha256 --no-install-recommends --print-uris -y install "$@" |
    sed -n "s/^'\([^']*\)' \([^ ]*\) [0-9]* \(.*\)/\1 \2 \3/p" >"$dir/packages.txt"
cd "$dir/debs"
cut -d' ' -f1,2 "$dir/packages.txt" | xargs -P 8 -n 2 sh -c 'curl -fsS --retry 2 -o "$1" "$0"'
while read -r _ file sum; do
    case $sum in
    SHA512:*) echo "${sum#*:}  $file" | sha512sum -c --quiet ;;
    SHA256:*) echo "${sum#*:}  $file" | sha256sum -c --quiet ;;
    *) echo "no strong checksum for $file: $sum" >&2; exit 1 ;;
    esac
    dpkg-deb --fsys-tarfile "$file" | tar -xf - -C "$dir/root" --keep-directory-symlink --no-same-owner --exclude='./dev/*'
done <"$dir/packages.txt"
ln -sfn gcc "$dir/root/usr/bin/cc"; ln -sfn bash "$dir/root/usr/bin/sh"; ln -sfn gawk "$dir/root/usr/bin/awk"
rm -rf "$dir/debs" "$dir/no_status" "$dir/root/usr/share/"{doc,man,locale}
