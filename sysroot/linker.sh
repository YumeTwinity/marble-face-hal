#!/usr/bin/env python3
import os
import shutil
import subprocess
import sys

script_dir = os.path.dirname(os.path.abspath(__file__))
lib_dir = os.path.join(script_dir, "lib")

lld = None
for candidate in (
    os.path.expanduser("~/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld"),
    shutil.which("rust-lld"),
    shutil.which("ld.lld"),
):
    if candidate and os.path.isfile(candidate):
        lld = candidate
        break

if not lld:
    sys.stderr.write("error: neither rust-lld nor ld.lld found\n")
    sys.exit(1)

args = [
    lld,
    "-flavor", "gnu",
    "--dynamic-linker=/system/bin/linker64",
    "-L", lib_dir,
    "-rpath", "/system_ext/lib64/marble_face",
    "--allow-shlib-undefined",
]
for a in sys.argv[1:]:
    if a in ("-nodefaultlibs", "-lunwind", "-lgcc"):
        continue
    if a.startswith("-Wl,"):
        args.extend(a[4:].split(","))
    else:
        args.append(a)
args.extend(["-lc", "-lm", "-ldl", "-llog"])
sys.exit(subprocess.call(args))
