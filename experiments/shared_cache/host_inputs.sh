#!/bin/bash
# Prints the system files that end up in linked Rust outputs (macros, build scripts, programs), to compare machines.
dpkg-query -W -f '${Package} ${Version}\n' libc6 libc6-dev binutils gcc-13 gcc-11 gcc-10 libgcc-13-dev 2>/dev/null
for f in crt1.o crti.o crtn.o Scrt1.o crtbeginS.o crtendS.o libc.so.6 libgcc_s.so.1 libc.so; do p="$(cc -print-file-name=$f)"; echo "$f $(sha256sum "$p" 2>/dev/null | cut -c1-12)"; done
echo "ld $(sha256sum "$(readlink -f "$(cc -print-prog-name=ld)")" | cut -c1-12)"; echo "cc $(sha256sum "$(readlink -f "$(command -v cc)")" | cut -c1-12)"
