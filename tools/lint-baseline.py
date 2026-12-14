#!/usr/bin/env python3
"""Fail when a file gains formatting differences or Clippy warnings.

tools/lint-baseline.py            compare the tree with tools/lint-baseline.txt
tools/lint-baseline.py --update   record the tree as the new baseline

Counts are kept per file and per lint, so existing warnings stay allowed
while a new one in the same file fails. Clippy's lints change between
toolchains, so the baseline records the version that wrote it.
"""

import collections
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
BASELINE = ROOT / "tools" / "lint-baseline.txt"


def run(*args):
    return subprocess.run(args, cwd=ROOT, capture_output=True, text=True)


def formatting():
    found = run("cargo", "fmt", "--all", "--", "--check", "--color", "never")
    counts = collections.Counter()
    for line in found.stdout.splitlines():
        match = re.match(r"Diff in (.+?)(?::| at line )\d+:?$", line)
        if match:
            path = pathlib.Path(match[1]).resolve().relative_to(ROOT)
            counts[path.as_posix(), "rustfmt"] += 1
    if found.returncode != 0 and not counts:
        sys.exit(f"cargo fmt failed:\n{found.stderr}")
    return counts


def clippy():
    found = run(
        "cargo", "clippy", "--locked", "--release", "--workspace", "--all-targets",
        "--message-format=json", "--", "-A", "clippy::approx_constant",
    )
    if found.returncode != 0:
        sys.exit(f"cargo clippy failed:\n{found.stderr}")
    # A file compiled for two targets reports the same warning twice.
    seen = set()
    for line in found.stdout.splitlines():
        item = json.loads(line)
        if item.get("reason") != "compiler-message":
            continue
        message = item["message"]
        if message["level"] != "warning":
            continue
        span = next((s for s in message["spans"] if s["is_primary"]), None)
        if span is None:
            continue
        code = (message["code"] or {}).get("code", "warning")
        seen.add((span["file_name"], code, span["line_start"], span["column_start"]))
    return collections.Counter((path, code) for path, code, _, _ in seen)


def main():
    if sys.argv[1:] not in ([], ["--update"]):
        sys.exit(__doc__)
    version = run("cargo", "clippy", "--version").stdout.strip()
    counts = formatting() + clippy()
    if sys.argv[1:]:
        rows = [f"{n}\t{path}\t{code}" for (path, code), n in sorted(counts.items())]
        BASELINE.write_text("\n".join([f"# {version}", *rows]) + "\n")
        print(f"recorded {sum(counts.values())} findings in {len(rows)} rows")
        return
    header, *rows = BASELINE.read_text().splitlines()
    if header != f"# {version}":
        print(f"note: the baseline was written by {header[2:]}, this is {version}")
    allowed = collections.Counter()
    for row in rows:
        n, path, code = row.split("\t")
        allowed[path, code] = int(n)
    grown = sorted(counts - allowed)
    for path, code in grown:
        print(f"{path}: {code} rose from {allowed[path, code]} to {counts[path, code]}")
    if grown:
        sys.exit(1)
    fixed = sum((allowed - counts).values())
    print(f"no new findings ({sum(counts.values())} existing, {fixed} fewer than baseline)")


if __name__ == "__main__":
    main()
