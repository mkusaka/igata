"""NEW finite-product acquisition-only bounded tar projection.

No extraction, no member launch, no path writes, no subprocess, no network.
Consume one already verified gzip stream. Retain only bounded version text,
and validated canonical member metadata for a digest, never archive files.
Only basic POSIX ustar and non-sparse old-GNU regular/directory headers are
admitted. Unknown or legitimate-but-unqualified extensions stop.
"""
from dataclasses import dataclass
import hashlib
import json
import math
import re
import zlib

ROOT = "kani-0.69.0"
FIELDS = (
    ROOT + "/rust-toolchain-version",
    ROOT + "/rustc-version",
)
CHUNK = 65536
ZERO = b"\0" * 512
@dataclass(frozen=True)
class Limits:
    expanded: int = 1073741824
    member: int = 268435456
    count: int = 20000
    path: int = 512
    version: int = 4096

DEFAULT = Limits()

class Refuse(Exception):
    pass

def bad(code):
    raise Refuse(code)

def sha(data):
    return hashlib.sha256(data).hexdigest()

def compact(data):
    return (json.dumps(data, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")

def budget_ok(remaining, cap, reserve):
    return (type(remaining) in (int, float) and math.isfinite(remaining) and
            type(cap) is int and type(reserve) is int and cap > 0 and reserve >= 0
            and remaining >= cap + reserve)

def limits_ok(limits):
    return type(limits) is Limits and all(
        type(v) is int and 0 < v <= top
        for v, top in zip(
            (limits.expanded, limits.member, limits.count, limits.path, limits.version),
            (DEFAULT.expanded, DEFAULT.member, DEFAULT.count, DEFAULT.path, DEFAULT.version),
        )
    )

class Expanded:
    def __init__(self, stream, limit, check):
        self.stream = stream
        self.limit = limit
        self.check = check
        self.dec = zlib.decompressobj(16 + zlib.MAX_WBITS)
        self.pending = b""
        self.buffer = bytearray()
        self.total = 0
        self.source_eof = False
        self.finished = False

    def fill(self):
        if self.finished:
            return
        self.check()
        if not self.pending and not self.source_eof:
            self.pending = self.stream.read(CHUNK)
            if type(self.pending) is not bytes or len(self.pending) > CHUNK:
                bad("compressed_read_shape")
            if not self.pending:
                self.source_eof = True
        feed = self.pending
        try:
            out = self.dec.decompress(feed, min(CHUNK, self.limit - self.total + 1))
        except zlib.error:
            bad("gzip_invalid")
        self.pending = self.dec.unconsumed_tail
        self.total += len(out)
        if self.total > self.limit:
            bad("expanded_cap")
        self.buffer.extend(out)
        self.check()
        if self.dec.eof:
            if self.dec.unused_data or self.pending or self.stream.read(1):
                bad("gzip_extra_or_concatenated")
            self.finished = True
        elif not out:
            if self.source_eof and not self.pending:
                bad("gzip_incomplete")
            if self.pending and self.pending == feed:
                bad("gzip_no_progress")

    def some(self, count):
        if not 0 < count <= CHUNK:
            bad("reader_internal_bound")
        while not self.buffer and not self.finished:
            self.fill()
        n = min(count, len(self.buffer))
        out = bytes(self.buffer[:n])
        del self.buffer[:n]
        return out

    def exact(self, count):
        if not 0 <= count <= CHUNK:
            bad("reader_internal_bound")
        out = bytearray()
        while len(out) < count:
            part = self.some(count - len(out))
            if not part:
                bad("tar_truncated")
            out.extend(part)
        return bytes(out)

    def skip(self, count):
        if count < 0:
            bad("reader_internal_bound")
        while count:
            n = min(CHUNK, count)
            self.exact(n)
            count -= n

def cstr(field):
    a, found, b = field.partition(b"\0")
    if found and any(b):
        bad("header_string_padding")
    if any(x < 32 or x > 126 for x in a):
        bad("header_string_alphabet")
    return a.decode("ascii")

def octal(field, empty=False):
    if not field.strip(b"\0 "):
        if empty:
            return 0
        bad("header_number_empty")
    match = re.fullmatch(rb" *([0-7]+)[\0 ]*", field)
    if match is None:
        bad("header_number_encoding")
    return int(match.group(1), 8)

def path_name(name, kind, limit):
    if len(name.encode("ascii")) > limit or not name:
        bad("member_path_cap")
    if kind == "directory" and name.endswith("/"):
        name = name[:-1]
    if not name or name.endswith("/") or name.startswith("/"):
        bad("member_path_canonical")
    parts = name.split("/")
    if parts[0] != ROOT:
        bad("member_root")
    if any(p in ("", ".", "..") or not re.fullmatch(r"[A-Za-z0-9._+@=-]+", p) for p in parts):
        bad("member_path_canonical")
    if name == ROOT and kind != "directory":
        bad("root_not_directory")
    return name

def parse_header(h, limits):
    if len(h) != 512 or h == ZERO:
        bad("header_shape")
    expected = octal(h[148:156])
    if expected != sum(h[:148]) + 8*32 + sum(h[156:]):
        bad("header_checksum")
    typ = h[156:157]
    if typ in (b"0", b"\0"):
        kind = "regular"
    elif typ == b"5":
        kind = "directory"
    else:
        bad("member_type")
    if any(h[157:257]):
        bad("link_or_unqualified_metadata")
    mode = octal(h[100:108])
    if mode > 0o7777:
        bad("header_mode")
    octal(h[108:116])
    octal(h[116:124])
    size = octal(h[124:136])
    octal(h[136:148])
    if octal(h[329:337], empty=True) or octal(h[337:345], empty=True):
        bad("device_fields")
    if kind == "directory" and size:
        bad("directory_size")
    if size > limits.member:
        bad("member_size_cap")
    name = cstr(h[:100])
    if not name:
        bad("member_path_empty")
    magic = h[257:265]
    cstr(h[265:297])
    cstr(h[297:329])
    if magic == b"ustar\x0000":
        prefix = cstr(h[345:500])
        if any(h[500:512]):
            bad("ustar_extra")
        if prefix:
            name = prefix + "/" + name
    elif magic == b"ustar  \0":
        # GNU tar manual oldgnu_header has two optional time fields, then
        # multivolume/sparse/extra fields. Admit no nonzero extension data.
        octal(h[345:357], empty=True)
        octal(h[357:369], empty=True)
        if any(h[369:512]):
            bad("gnu_extension")
    else:
        bad("header_format")
    return path_name(name, kind, limits.path), kind, size

def recorded(field, data, limits):
    if not 1 <= len(data) <= limits.version or any(x not in (10,) and not 32 <= x <= 126 for x in data):
        bad("version_text_shape")
    info = {"bytes": len(data), "sha256": sha(data), "value": None, "known_shape": False}
    text = data.decode("ascii")
    if field == FIELDS[0]:
        # env!(RUSTUP_TOOLCHAIN) written without added newline by builder.
        pat = r"beta-[0-9]{4}-[0-9]{2}-[0-9]{2}(?:-x86_64-unknown-linux-gnu)?"
    elif field == FIELDS[1]:
        # Builder writes rustc --version stdout unchanged. Do not invent its
        # actual release number/hash/date. Admit known one-line syntax only.
        pat = r"rustc [0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}(?:-beta(?:\.[0-9]{1,3})?|-nightly)? \([0-9a-f]{9,40} [0-9]{4}-[0-9]{2}-[0-9]{2}\)\n"
    else:
        bad("version_field_identity")
    if re.fullmatch(pat, text):
        info["value"] = text.rstrip("\n")
        info["known_shape"] = True
    return info

def inventory(stream, check, limits=DEFAULT):
    if not limits_ok(limits):
        bad("limits_unqualified")
    read = Expanded(stream, limits.expanded, check)
    rows = {}
    versions = {}
    regular_bytes = 0
    while True:
        h = read.exact(512)
        if h == ZERO:
            if read.exact(512) != ZERO:
                bad("tar_end_marker")
            padding = 0
            while True:
                b = read.some(CHUNK)
                if not b:
                    break
                if any(b):
                    bad("tar_trailing_nonzero")
                padding += len(b)
            if padding % 512:
                bad("tar_trailing_alignment")
            break
        if len(rows) >= limits.count:
            bad("member_count_cap")
        path, kind, size = parse_header(h, limits)
        if path in rows:
            bad("member_path_duplicate")
        rows[path] = (kind, size)
        if kind == "regular":
            regular_bytes += size
        if path in FIELDS:
            if kind != "regular" or not 1 <= size <= limits.version:
                bad("version_member_shape")
            versions[path] = recorded(path, read.exact(size), limits)
        else:
            read.skip(size)
        pad = (-size) % 512
        if pad and any(read.exact(pad)):
            bad("member_padding")
    if not read.finished or rows.get(ROOT) != ("directory", 0) or set(versions) != set(FIELDS):
        bad("required_members_or_eof")
    # All listed member parents must be explicit directories, not file-path
    # aliases or implicit unreviewed directory structures.
    digest = hashlib.sha256()
    for i, path in enumerate(sorted(rows)):
        if i % 128 == 0:
            check()
        parts = path.split("/")
        for end in range(1, len(parts)):
            if rows.get("/".join(parts[:end])) != ("directory", 0):
                bad("member_parent")
        kind, size = rows[path]
        digest.update(compact([path, kind, size]))
    check()
    # No path listing exported. Digest is canonical member metadata only,
    # NOT a per-file content digest or installed executable identity.
    return {
        "scope": "acquisition_metadata_only",
        "archive_member_count": len(rows),
        "regular_member_count": sum(k == "regular" for k, _ in rows.values()),
        "regular_declared_bytes": regular_bytes,
        "expanded_bytes": read.total,
        "canonical_member_metadata_sha256": digest.hexdigest(),
        "recorded_toolchain": versions[FIELDS[0]],
        "recorded_rustc": versions[FIELDS[1]],
        "prereg_toolchain_match": versions[FIELDS[0]]["value"] in (
            "beta-2026-12-22", "beta-2026-12-22-x86_64-unknown-linux-gnu"
        ),
        "proof_credit": 0,
        "negative_eligible": False,
        "archive_extracted": False,
        "installed_toolchain_identity": False,
    }
