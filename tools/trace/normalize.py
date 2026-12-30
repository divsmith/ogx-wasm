#!/usr/bin/env python3
"""Turn capture.py's raw.log into the trace format "<op> <addr> <size> <value>".

  python3 tools/trace/normalize.py artifacts/trace/run2/raw.log artifacts/trace/reference.trace

The linear pc of each access goes to <out>.pc (same line numbering), which
compare.py uses only to report milestones.
"""
import argparse
import re

LINE = re.compile(r"^(ir|ow|mr|mw) ([0-9a-f]{8}) ([124]) ([0-9a-f]+) ([0-9a-f]{8})$")


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("raw")
    ap.add_argument("out")
    ap.add_argument("--max-lines", type=int)
    args = ap.parse_args()
    n = bad = 0
    with open(args.raw) as f, open(args.out, "w") as out, open(args.out + ".pc", "w") as pcs:
        for line in f:
            if not line.endswith("\n"):
                break  # truncated by process exit
            m = LINE.match(line[:-1])
            if not m:
                bad += 1
                continue
            out.write(" ".join(m.groups()[:4]) + "\n")
            pcs.write(m[5] + "\n")
            n += 1
            if n == args.max_lines:
                break
    print(f"{args.out}: {n} accesses, {bad} malformed lines skipped")


if __name__ == "__main__":
    main()
