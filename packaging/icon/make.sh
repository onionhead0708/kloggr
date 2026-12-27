#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Makes kloggr's PNG and ICO icons from the SVGs here; see README.md.
set -euo pipefail
cd "$(dirname "$0")"
resvg=${RESVG:-resvg}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

draw() { for n in "${@:3}"; do "$resvg" -w "$n" -h "$n" "$1" "$work/$2$n.png"; done; }
draw kloggr-small.svg win 16 20 24 32 40 48 64
draw kloggr.svg win 128 256
draw kloggr-mac.svg mac 1024
cp "$work/win128.png" ../../crates/kloggr-app/assets/kloggr-128.png
cp "$work/win256.png" ../linux/kloggr.png
cp "$work/mac1024.png" ../macos/kloggr-1024.png
python3 - "$work" <<'PY'
import sys
from PIL import Image
def load(sizes):
    return [Image.open(f"{sys.argv[1]}/win{n}.png") for n in sizes]
sizes = (16, 20, 24, 32, 40, 48, 64, 128)
load([256])[0].save("../windows/kloggr.ico", append_images=load(sizes),
                    sizes=[(n, n) for n in (*sizes, 256)], bitmap_format="bmp")
PY
