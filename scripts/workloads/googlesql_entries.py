"""Collect literal wasmify method names used by the GoogleSQL workload."""

from pathlib import Path
import re


def methods(directory):
    pattern = re.compile(r'"(w_[0-9]+_[0-9]+)"')
    names = set()
    for source in sorted(directory.glob("googlesql_*.rs")):
        names.update(pattern.findall(source.read_text(encoding="utf-8")))
    if not names:
        raise ValueError("no GoogleSQL guest methods found")
    return sorted(names)


if __name__ == "__main__":
    print(*methods(Path(__file__).parent), sep="\n")
