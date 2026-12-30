#!/usr/bin/env python3
"""Writes a highlighters.toml with kloggr's built-in "Log levels" set active,
for scripts/screenshots.sh. Usage: highlighters.py BUILTIN_SET.toml OUT_DIR"""
import sys
import tomllib
from pathlib import Path

src = tomllib.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))


def value(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, int):
        return str(v)
    return "'" + v + "'" if "'" not in v else '"' + v.replace("\\", "\\\\").replace('"', '\\"') + '"'


out = ['version = 1', 'active = ["screenshots"]', "", "[[sets]]", 'id = "screenshots"',
       "name = " + value(src["name"])]
for h in src.get("highlighters", []):
    out.append("")
    out.append("[[sets.highlighters]]")
    out.extend(f"{k} = {value(v)}" for k, v in h.items())
Path(sys.argv[2], "highlighters.toml").write_text("\n".join(out) + "\n", encoding="utf-8")
