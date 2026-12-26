#!/usr/bin/env python3
"""Check local Rust edits between full workspace formatting checks."""

import os
from pathlib import Path
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]


def rust_paths(*args: str) -> set[str]:
    # pumpkin-data includes these generated modules with #[rustfmt::skip].
    output = subprocess.check_output(
        ["git", *args, "--", "*.rs", ":(exclude)crates/pumpkin-data/src/generated/**"],
        cwd=ROOT,
    )
    return {os.fsdecode(path) for path in output.split(b"\0") if path}


def main() -> int:
    changed = rust_paths(
        "diff", "--name-only", "-z", "--no-renames", "--diff-filter=AMT", "HEAD"
    )
    changed.update(rust_paths("ls-files", "-z", "--others", "--exclude-standard"))
    files = sorted(path for path in changed if not (ROOT / path).is_symlink())
    if not files:
        print("No local Rust edits to check.")
        return 0

    print("Checking local Rust edits", *files, sep="\n  ", flush=True)
    return subprocess.run(
        [
            "rustfmt",
            "--edition",
            "2024",
            "--check",
            "--config",
            "skip_children=true",
            "--",
            *files,
        ],
        cwd=ROOT,
    ).returncode


if __name__ == "__main__":
    sys.exit(main())
