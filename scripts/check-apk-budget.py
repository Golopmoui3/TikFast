#!/usr/bin/env python3
"""Enforces TikFast APK size budget (<20 MB), native ABI libs, and STORED resources.arsc."""

from __future__ import annotations

import argparse
import sys
import zipfile
from pathlib import Path

REQUIRED_LIBS = (
    "lib/arm64-v8a/libttfast.so",
    "lib/armeabi-v7a/libttfast.so",
)
BYTES_PER_MIB = 1024 * 1024


def format_mib(num_bytes: int) -> str:
    return f"{num_bytes / BYTES_PER_MIB:.2f} MiB ({num_bytes:,} bytes)"


def check_apk(apk_path: Path, max_mb: float, top_n: int) -> int:
    if not apk_path.is_file():
        print(f"ERROR: APK file not found: {apk_path}", file=sys.stderr)
        return 1

    apk_size = apk_path.stat().st_size
    max_bytes = int(max_mb * BYTES_PER_MIB)
    errors: list[str] = []

    print(f"APK: {apk_path}")
    print(f"Size: {format_mib(apk_size)} | Budget: <= {max_mb:.2f} MiB")

    if apk_size > max_bytes:
        errors.append(f"APK exceeds budget: {format_mib(apk_size)} > {max_mb:.2f} MiB")

    try:
        with zipfile.ZipFile(apk_path, "r") as zf:
            infos = zf.infolist()
            by_name = {info.filename: info for info in infos}

            for lib in REQUIRED_LIBS:
                if lib not in by_name:
                    errors.append(f"Missing required native library: {lib}")
                else:
                    info = by_name[lib]
                    print(f"OK native lib: {lib} ({format_mib(info.file_size)}, compress={info.compress_type})")

            arsc = by_name.get("resources.arsc")
            if arsc is None:
                errors.append("Missing resources.arsc in APK")
            elif arsc.compress_type != zipfile.ZIP_STORED:
                errors.append(
                    f"resources.arsc must be STORED (0) for Android 11+, got compress_type={arsc.compress_type}"
                )
            else:
                print(f"OK resources.arsc: STORED ({format_mib(arsc.file_size)})")

            print(f"\nTop {top_n} largest entries (compressed size):")
            for info in sorted(infos, key=lambda i: i.compress_size, reverse=True)[:top_n]:
                print(
                    f"  {info.compress_size / 1024:8.1f} KiB (raw {info.file_size / 1024:8.1f} KiB)  {info.filename}"
                )
    except zipfile.BadZipFile as exc:
        print(f"ERROR: invalid APK archive: {exc}", file=sys.stderr)
        return 1

    if errors:
        print("\nFAILED:", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print("\nOK: APK satisfies all TikFast size and packaging guardrails.")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Check TikFast APK size and structure budget.")
    parser.add_argument("apk", type=Path, help="Path to APK file")
    parser.add_argument("--max-mb", type=float, default=20.0, help="Maximum APK size in MiB (default: 20)")
    parser.add_argument("--top", type=int, default=10, help="Show top N largest entries (default: 10)")
    args = parser.parse_args()
    return check_apk(args.apk, args.max_mb, args.top)


if __name__ == "__main__":
    raise SystemExit(main())
