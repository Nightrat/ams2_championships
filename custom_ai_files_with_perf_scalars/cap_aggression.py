"""Cap every driver's <aggression> in AMS2 Custom AI files, writing copies.

    python cap_aggression.py F-Classic_Gen1.xml [more.xml ...] [--max 0.6] [--out DIR]

The originals are never written. Each capped file goes to DIR (default: a
"capped_aggression" folder beside the first input) under its own name. AMS2 does
not load files from that sub-folder, so nothing changes in the game until the
copy is put in place of the original by hand.

Only the number inside <aggression>...</aggression> is touched, byte for byte:
the BOM, CRLF line endings, comments, driver order and every other value stay
as they were. Values at or below the cap are left exactly as written.
"""

import argparse
import re
import sys
from pathlib import Path

AGGRESSION = re.compile(rb"(<aggression>\s*)([0-9]*\.?[0-9]+)(\s*</aggression>)")


def cap_bytes(data: bytes, cap: float) -> tuple[bytes, int, int]:
    """Return the capped document, the number of values lowered and the total seen."""
    lowered = 0
    total = 0

    def repl(m: re.Match) -> bytes:
        nonlocal lowered, total
        total += 1
        if float(m.group(2)) <= cap:
            return m.group(0)
        lowered += 1
        return m.group(1) + f"{cap:.2f}".encode() + m.group(3)

    return AGGRESSION.sub(repl, data), lowered, total


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("files", nargs="+", type=Path, help="Custom AI XML files to read")
    ap.add_argument("--max", type=float, default=0.6, help="highest aggression kept (default 0.6)")
    ap.add_argument("--out", type=Path, help="folder for the capped copies")
    args = ap.parse_args()

    if not 0.0 <= args.max <= 1.0:
        print("--max must be between 0 and 1", file=sys.stderr)
        return 2

    out_dir = args.out or args.files[0].resolve().parent / "capped_aggression"
    out_dir.mkdir(parents=True, exist_ok=True)

    failed = False
    for src in args.files:
        src = src.resolve()
        dst = out_dir.resolve() / src.name
        if dst == src:
            print(f"{src.name}: output would overwrite the original, skipped", file=sys.stderr)
            failed = True
            continue
        try:
            data = src.read_bytes()
        except OSError as e:
            print(f"{src.name}: cannot read ({e}), skipped", file=sys.stderr)
            failed = True
            continue
        capped, lowered, total = cap_bytes(data, args.max)
        if total == 0:
            print(f"{src.name}: no <aggression> values found, skipped", file=sys.stderr)
            failed = True
            continue
        dst.write_bytes(capped)
        print(f"{src.name}: {lowered} of {total} drivers lowered to {args.max:.2f} -> {dst}")

    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
