#!/usr/bin/env python3
"""Validate a release version and identify the previous released git tag."""
from pathlib import Path
import re
import subprocess
import sys

MAX_MOBILE_CODE = 2_100_000_000
VERSION = re.compile(r"v?(0|[1-9][0-9]{0,3})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})")


def parse_version(value):
    match = VERSION.fullmatch(value)
    if not match:
        raise ValueError("Use MAJOR.MINOR.PATCH, optionally prefixed with v")
    version = tuple(map(int, match.groups()))
    code = version[0] * 1_000_000 + version[1] * 1_000 + version[2]
    if not 0 < code <= MAX_MOBILE_CODE:
        raise ValueError("Version is outside the supported mobile version-code range")
    return version, code


def versioned_tags(tags):
    result = {}
    for tag in tags:
        if not tag.startswith("v"):
            continue
        try:
            version, _ = parse_version(tag)
        except ValueError:
            continue
        result[version] = tag
    return result


def release_info(value, tags, ancestors):
    version, code = parse_version(value)
    releases = versioned_tags(tags)
    previous = ""
    if releases:
        highest = max(releases)
        previous = releases[highest]
        if version <= highest:
            raise ValueError(f"Version must be newer than {previous}")
        if previous not in ancestors:
            raise ValueError(f"Last release {previous} is not in the selected commit's history")
    normalized = ".".join(map(str, version))
    return {"version": normalized, "tag": "v" + normalized, "version_code": str(code), "previous_tag": previous}


def apply_version(value, root=Path(".")):
    version, code = parse_version(value)
    normalized = ".".join(map(str, version))
    package = r'(?m)(^name = "soletrando"\nversion = ")[^"\n]+(")'
    changes = {
        "Cargo.toml": [(package, normalized)],
        "Cargo.lock": [(package, normalized)],
        "android/app/build.gradle.kts": [
            (r'(versionCode = providers\.gradleProperty\("soletrandoVersionCode"\)\.orNull\?\.toInt\(\) \?: )[0-9]+()', str(code)),
            (r'(versionName = providers\.gradleProperty\("soletrandoVersion"\)\.orNull \?: ")[^"\n]+(")', normalized),
        ],
        "packaging/macos/Info.plist": [
            (r'(<key>CFBundleShortVersionString</key>\s*<string>)[^<]+(</string>)', normalized),
            (r'(<key>CFBundleVersion</key>\s*<string>)[^<]+(</string>)', normalized),
        ],
    }
    updated = {}
    for name, replacements in changes.items():
        path = root / name
        original = text = path.read_text()
        for pattern, replacement in replacements:
            text, count = re.subn(pattern, lambda match: match[1] + replacement + match[2], text)
            if count != 1:
                raise ValueError(f"Could not uniquely locate the version in {name}")
        if text != original:
            updated[path] = text
    for path, text in updated.items():
        path.write_text(text)
    return normalized


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "apply":
        try:
            print("Applied version " + apply_version(sys.argv[2]))
        except ValueError as error:
            raise SystemExit(str(error)) from error
        return
    if len(sys.argv) != 2:
        raise SystemExit("Usage: release-version.py MAJOR.MINOR.PATCH")
    tags = subprocess.check_output(["git", "tag", "--list"], text=True).splitlines()
    ancestors = subprocess.check_output(["git", "tag", "--merged", "HEAD"], text=True).splitlines()
    try:
        info = release_info(sys.argv[1], tags, ancestors)
    except ValueError as error:
        raise SystemExit(str(error)) from error
    for key, value in info.items():
        print(f"{key}={value}")


if __name__ == "__main__":
    main()
