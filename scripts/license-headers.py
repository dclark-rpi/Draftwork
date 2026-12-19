"""Puts the licence header at the top of every Rust source file of Draftwork.

    python scripts/license-headers.py           # adds the header where it is missing
    python scripts/license-headers.py --check   # lists the files without it (exit code 1)

The header names the licence (SPDX identifier) and the copyright holder; the full text
is in LICENSE. Files that already have it are left as they are.
"""

import pathlib
import sys

HEADER = [
    "// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause",
    "// Copyright 2026 Manuel Finessi. See LICENSE.",
]
MARK = "SPDX-License-Identifier"

root = pathlib.Path(__file__).resolve().parent.parent
files = sorted(p for p in (root / "crates").rglob("*.rs") if "target" not in p.parts)
missing = []
for path in files:
    raw = path.read_bytes().decode("utf-8")
    if MARK in raw.split("\n", 3)[0] or MARK in "\n".join(raw.split("\n")[:3]):
        continue
    missing.append(path)
    if "--check" not in sys.argv:
        nl = "\r\n" if "\r\n" in raw else "\n"
        text = raw.lstrip("\ufeff")
        path.write_bytes((nl.join(HEADER) + nl + text).encode("utf-8"))

for path in missing:
    print(path.relative_to(root))
print(f"{len(missing)} of {len(files)} files {'without the header' if '--check' in sys.argv else 'given the header'}")
sys.exit(1 if missing and "--check" in sys.argv else 0)
