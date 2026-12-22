#!/bin/sh
# Packt alles zum Installieren in eine ZIP neben diesem Ordner (ohne target/ und Arbeitsnotizen).
set -eu
cd "$(dirname "$0")"
python3 - "$PWD" ../wmaker-alya-installer.zip <<'P'
import os, sys, zipfile
src, out = sys.argv[1:]
skip, n = {"target", ".git", "__pycache__"}, 0
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for d, dirs, files in os.walk(src):
        dirs[:] = sorted(x for x in dirs if x not in skip)
        for f in sorted(files):
            p = os.path.join(d, f)
            if p != os.path.join(src, "WEITER.md"):
                z.write(p, os.path.join("wmaker-alya", os.path.relpath(p, src))); n += 1
print(f"{os.path.abspath(out)}: {n} Dateien, {os.path.getsize(out) / 1e6:.1f} MB")
P
