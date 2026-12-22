#!/bin/bash
# Usage: sizes.sh TARGET_DIR...   Disk use (MiB) of each dev target by file type, hardlinks counted once.
for t in "$@"; do
    echo "== $(basename "$t")"
    find "$t" -type f -printf '%i %k %P\n' | sort -u -k1,1n | awk '
        { p = $3; k = "other"
          if (p ~ /\/incremental\//) k = "incremental"
          else if (p ~ /\.rlib$/) k = "rlib"; else if (p ~ /\.rmeta$/) k = "rmeta"
          else if (p ~ /\.so$/) k = "shared libraries (proc macros, cdylib)"; else if (p ~ /\.(o|dwo)$/) k = "object files"
          else if (p ~ /build[-_]script/) k = "build script programs"
          else if (p ~ /\.(d|json|html|timestamp)$/) k = "small text"
          # Cargo 1.100 keeps every crate under build/PKG/HASH/out, so this is the fallback only
          else if (p ~ /\/build\/.*\.(a|c|h|rs)$/) k = "build script outputs"
          s[k] += $2; total += $2 }
        END { for (k in s) printf "%7.0f  %2.0f%%  %s\n", s[k]/1024, 100*s[k]/total, k; printf "%7.0f  total\n", total/1024 }' | sort -rn
done
