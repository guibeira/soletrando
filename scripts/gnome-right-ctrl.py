#!/usr/bin/env python3
"""Opt-in GNOME/Wayland mapping of Right Ctrl to F13 for dictation."""

import argparse
import ast
import os
from pathlib import Path
import subprocess
import sys

SCHEMA = "org.gnome.desktop.input-sources"
KEY = "xkb-options"
OPTION = "soletrando:rctrl"
FILES = {
    "rules/evdev": "! include %S/evdev\n\n! option = symbols\n  soletrando:rctrl = +soletrando(rctrl)\n",
    "symbols/soletrando": 'partial modifier_keys\nxkb_symbols "rctrl" {\n    replace key <RCTL> { type="ONE_LEVEL", [ F13 ] };\n    modifier_map None { <RCTL> };\n};\n',
}


def parse_options(value):
    value = value.strip()
    if value.startswith("@as "):
        value = value[4:]
    result = ast.literal_eval(value)
    if not isinstance(result, list) or any(not isinstance(item, str) for item in result):
        raise ValueError("Cannot read the current GNOME XKB options")
    return result


def options_for(current, enable):
    if enable:
        return current if OPTION in current else [*current, OPTION]
    return [item for item in current if item != OPTION]


def read_options():
    return parse_options(subprocess.check_output(["gsettings", "get", SCHEMA, KEY], text=True))


def config_home():
    root = Path(os.environ.get("XDG_CONFIG_HOME", ""))
    return root if root.is_absolute() else Path.home() / ".config"


def install_mapping(root):
    # Never overwrite a pre-existing user keyboard layout or rules file.
    for relative, content in FILES.items():
        target = root / relative
        if target.is_symlink() or (target.exists() and target.read_text() != content):
            raise ValueError(f"Existing custom XKB configuration: {target}; no binding was changed")
    for relative, content in FILES.items():
        target = root / relative
        if not target.exists():
            target.parent.mkdir(parents=True, exist_ok=True)
            with target.open("x") as file:
                file.write(content)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["enable", "disable", "status"])
    action = parser.parse_args().action
    try:
        current = read_options()
        if action == "status":
            print("Right Ctrl mapping configured" if OPTION in current else "Right Ctrl mapping disabled")
            return
        enabled = action == "enable"
        if enabled:
            install_mapping(config_home() / "xkb")
        expected = options_for(current, enabled)
        if read_options() != current:
            raise ValueError("The GNOME keyboard options changed concurrently; try again")
        if expected != current:
            subprocess.run(["gsettings", "set", SCHEMA, KEY, repr(expected)], check=True)
        if read_options() != expected:
            raise ValueError("GNOME did not retain the requested options")
        print("Right Ctrl mapping enabled" if enabled else "Right Ctrl restored")
        print("Restart Soletrando after changing the mapping. A new GNOME login may be necessary.")
    except (ValueError, OSError, subprocess.CalledProcessError, SyntaxError) as exc:
        print(f"Dedicated Ctrl: {exc}", file=sys.stderr)
        raise SystemExit(1) from exc


if __name__ == "__main__":
    main()
