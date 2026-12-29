"""Prepare data-only SQL test vectors from two pinned test inputs.

This never runs Tcl. SQLLogicTest hashes are expanded by native sqlite3 and
validated before the generated Rust test sees the expected rows.
"""
import hashlib
from pathlib import Path
import re
import sqlite3
import sys


def emit(labels, output):
    with output.open("w", encoding="utf-8") as stream:
        for record in labels:
            if any(any(c in item for c in "\t\n\r") for item in record):
                raise ValueError("unexpected record separator")
            print(*record, sep="\t", file=stream)


def select1(source):
    # This exact section consists only of two literal forms of do_test
    # and four setup statements. Reject changes to that assumption.
    start = source.index("do_test select1-1.1 ")
    stop = source.index("set long ", start)
    body = source[start:stop]
    entries = []
    tag = None
    for line in body.splitlines():
        if not line or line.startswith("#"):
            continue
        if tag is not None:
            block.append(line)
            if line.startswith("} "):
                sql, = re.findall(r"execsql \{([^{}]+)\}", "\n".join(block))
                expected = line[3:-1]
                kind = "query"
                if expected.startswith("1 {"):
                    expected = expected[3:-1]
                    kind = "error"
                entries.append((tag, kind, sql.replace("\n", " "), expected))
                tag = None
        elif line.startswith("do_test select1-1."):
            tag = line.split()[1]
            block = []
        elif line.startswith("execsql {") and line.endswith("}"):
            entries.append(("setup", "execute", line[9:-1], ""))
        else:
            raise ValueError(f"unexpected select1 input: {line}")
    if tag is not None or len(entries) != 24 or entries[-1][0] != "select1-1.13":
        raise ValueError("incomplete select1-1 extraction")
    return entries


def logic(source):
    native = sqlite3.connect(":memory:")
    entries = []
    queries = values = 0
    for part in source.strip().split("\n\n"):
        header, body = part.split("\n", 1)
        if header == "statement ok":
            native.execute(body)
            entries.append(("setup", "execute", body, ""))
            continue
        if not re.fullmatch(r"query I+ nosort", header):
            raise ValueError(f"unexpected query type: {header}")
        sql, expected = body.split("\n----")
        cursor = native.execute(sql)
        if len(cursor.description) != len(header.split()[1]):
            raise ValueError("column count mismatch")
        result = [str(v) for row in cursor for v in row]
        literal = "".join(value + "\n" for value in result)
        # MD5 is the historical SQLLogicTest output format. Input integrity
        # is checked separately with SHA-256 by the shell harness.
        if "values hashing to" in expected:
            digest = hashlib.md5(literal.encode(), usedforsecurity=False).hexdigest()
            actual = f"{len(result)} values hashing to {digest}"
        else:
            actual = literal.strip()
        if expected.strip() != actual:
            raise ValueError(f"reference mismatch at query {queries + 1}")
        queries += 1
        values += len(result)
        entries.append((f"logic-{queries}", "query", sql.replace("\n", " "), " ".join(result)))
    native.close()
    if (queries, values, len(entries)) != (1000, 78819, 1031):
        raise ValueError("incomplete SQLLogicTest extraction")
    return entries


if __name__ == "__main__":
    directory = Path(sys.argv[1])
    for name, extract in [("select1", select1), ("logic", logic)]:
        records = extract((directory / f"{name}.test").read_text(encoding="utf-8"))
        emit(records, directory / f"{name}.tsv")
        print(f"Prepared {len(records)} {name} records")
