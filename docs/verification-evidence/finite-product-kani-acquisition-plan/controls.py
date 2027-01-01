"""Acquisition-only pure in-memory hard preflight, no network/files/solver.

All fixtures fabricated; neither gzip fixture nor recorded version is actual
Kani or Rust evidence. Controls run against the SAME inventory and HTTP
predicate code under smaller synthetic resource caps; strict actual caps
remain unchanged.
"""
import io
import zlib
from inventory import DEFAULT, FIELDS, ROOT, ZERO, Limits, Refuse, inventory, budget_ok
from transport import URL, REDIRECT_HOST, authority, body_headers, redirect_header, proxy_absent
from guard import OOM_KEYS, oom_unchanged

def check():
    return None

def require(value):
    if value is not True:
        raise Refuse("synthetic_predicate")

def oct_field(n, width):
    data = format(n, "o").encode("ascii")
    if len(data) >= width:
        raise Refuse("synthetic_fixture")
    return b"0" * (width-len(data)-1) + data + b"\0"

def checksum(h):
    h[148:156] = b" " * 8
    h[148:156] = format(sum(h), "06o").encode("ascii") + b"\0 "
    return h

def header(name, size, typ=b"0", gnu=False):
    h = bytearray(512)
    n = name.encode("ascii")
    if not 1 <= len(n) < 100:
        raise Refuse("synthetic_fixture")
    h[:len(n)] = n
    h[100:108] = oct_field(0o755 if typ == b"5" else 0o644, 8)
    h[108:116] = oct_field(0, 8)
    h[116:124] = oct_field(0, 8)
    h[124:136] = oct_field(size, 12)
    h[136:148] = oct_field(1, 12)
    h[156:157] = typ
    h[257:265] = b"ustar  \0" if gnu else b"ustar\x0000"
    return checksum(h)

def item(name, data=b"", typ=b"0", gnu=False):
    return bytes(header(name, len(data), typ, gnu)) + data + b"\0" * ((-len(data)) % 512)

T = b"beta-2026-12-22-x86_64-unknown-linux-gnu"
R = b"rustc 999.1.0-beta.1 (abcdef123 2026-12-22)\n"
def entries(gnu=False):
    return (
        item(ROOT+"/", typ=b"5", gnu=gnu),
        item(FIELDS[0], T, gnu=gnu),
        item(FIELDS[1], R, gnu=gnu),
        item(ROOT+"/lib/", typ=b"5", gnu=gnu),
        item(ROOT+"/lib/example", b"opaque synthetic member", gnu=gnu),
    )

def tar(gnu=False, parts=None, final=ZERO+ZERO):
    return b"".join(entries(gnu) if parts is None else parts) + final

def gz(data):
    z = zlib.compressobj(wbits=31)
    return z.compress(data) + z.flush()

def project(data, limits=DEFAULT):
    return inventory(io.BytesIO(data), check, limits)

def version_shape_control():
    v = project(gz(tar()))
    require(v["archive_member_count"] == 5)
    require(v["regular_member_count"] == 3)
    require(v["prereg_toolchain_match"] is True)
    require(v["recorded_toolchain"]["value"] == T.decode("ascii"))
    require(v["recorded_rustc"]["value"] == R.decode("ascii").rstrip("\n"))
    require(v["proof_credit"] == 0 and type(v["proof_credit"]) is int)
    require(v["archive_extracted"] is False and v["installed_toolchain_identity"] is False)

def gnu_control():
    v = project(gz(tar(gnu=True)))
    require(v["archive_member_count"] == 5 and v["prereg_toolchain_match"] is True)

def unknown_version_control():
    p = list(entries())
    p[2] = item(FIELDS[1], b"unknown synthetic format")
    v = project(gz(tar(parts=p)))
    require(v["recorded_rustc"]["known_shape"] is False)
    require(v["recorded_rustc"]["value"] is None)
    require(v["proof_credit"] == 0)

def edit_first_header(index, content, fix=True, gnu=False):
    p = list(entries(gnu))
    h = bytearray(p[0][:512])
    h[index:index+len(content)] = content
    if fix:
        checksum(h)
    p[0] = bytes(h) + p[0][512:]
    return gz(tar(parts=p))

def extra(name, data=b"", typ=b"0"):
    return gz(tar(parts=entries()+(item(name, data, typ),)))

def member_padding_bad():
    p = list(entries())
    p[-1] = p[-1][:-1] + b"X"
    return gz(tar(parts=p))

def wrong_parent():
    p = list(entries())[:3]
    p.append(item(ROOT+"/file", b"plain"))
    p.append(item(ROOT+"/file/child", b"child"))
    return gz(tar(parts=p))

def version_big():
    p = list(entries())
    p[1] = item(FIELDS[0], b"X"*4097)
    return gz(tar(parts=p))

def version_dir():
    p = list(entries())
    p[1] = item(FIELDS[0]+"/", typ=b"5")
    return gz(tar(parts=p))

def bad_version_bytes():
    p = list(entries())
    p[1] = item(FIELDS[0], b"\0")
    return gz(tar(parts=p))

def refusals():
    good = gz(tar())
    return (
        ("gzip_truncation", lambda: project(good[:-4]), "gzip_incomplete"),
        ("gzip_concat", lambda: project(good+good), "gzip_extra_or_concatenated"),
        ("gzip_tail", lambda: project(good+b"tail"), "gzip_extra_or_concatenated"),
        ("gzip_crc", lambda: project(good[:-8]+bytes([good[-8]^1])+good[-7:]), "gzip_invalid"),
        ("gzip_bad_magic", lambda: project(b"not gzip"), "gzip_invalid"),
        ("expanded_cap", lambda: project(good, Limits(expanded=512)), "expanded_cap"),
        ("member_size_cap", lambda: project(good, Limits(member=8)), "member_size_cap"),
        ("member_count_cap", lambda: project(good, Limits(count=4)), "member_count_cap"),
        ("member_path_cap", lambda: project(good, Limits(path=16)), "member_path_cap"),
        ("version_size_cap", lambda: project(version_big()), "version_member_shape"),
        ("version_type", lambda: project(version_dir()), "version_member_shape"),
        ("version_ascii", lambda: project(bad_version_bytes()), "version_text_shape"),
        ("tar_single_end", lambda: project(gz(tar(final=ZERO))), "tar_truncated"),
        ("tar_bad_end", lambda: project(gz(tar(final=ZERO+b"X"*512))), "tar_end_marker"),
        ("tar_trailing", lambda: project(gz(tar(final=ZERO+ZERO+b"X"*512))), "tar_trailing_nonzero"),
        ("tar_alignment", lambda: project(gz(tar(final=ZERO+ZERO+b"\0"))), "tar_trailing_alignment"),
        ("member_padding", lambda: project(member_padding_bad()), "member_padding"),
        ("duplicate_root", lambda: project(extra(ROOT+"/", typ=b"5")), "member_path_duplicate"),
        ("duplicate_alias", lambda: project(extra(ROOT+"/lib", typ=b"5")), "member_path_duplicate"),
        ("parent_file", lambda: project(wrong_parent()), "member_parent"),
        ("unrooted", lambda: project(extra("other/file")), "member_root"),
        ("absolute", lambda: project(extra("/"+ROOT+"/file")), "member_path_canonical"),
        ("traversal", lambda: project(extra(ROOT+"/../escape")), "member_path_canonical"),
        ("double_slash", lambda: project(extra(ROOT+"//file")), "member_path_canonical"),
        ("backslash", lambda: project(extra(ROOT+"/x\\y")), "member_path_canonical"),
        ("symlink", lambda: project(extra(ROOT+"/bad", typ=b"2")), "member_type"),
        ("hardlink", lambda: project(extra(ROOT+"/bad", typ=b"1")), "member_type"),
        ("device", lambda: project(extra(ROOT+"/bad", typ=b"3")), "member_type"),
        ("fifo", lambda: project(extra(ROOT+"/bad", typ=b"6")), "member_type"),
        ("pax", lambda: project(extra(ROOT+"/bad", typ=b"x")), "member_type"),
        ("gnu_sparse", lambda: project(extra(ROOT+"/bad", typ=b"S")), "member_type"),
        ("gnu_longname", lambda: project(extra(ROOT+"/bad", typ=b"L")), "member_type"),
        ("header_checksum", lambda: project(edit_first_header(1,b"z",False)), "header_checksum"),
        ("header_unknown_magic", lambda: project(edit_first_header(257,b"BADMAGIC")), "header_format"),
        ("header_numeric", lambda: project(edit_first_header(124,b"\x80")), "header_number_encoding"),
        ("gnu_extension", lambda: project(edit_first_header(482,b"1",gnu=True)), "gnu_extension"),
        ("link_field", lambda: project(edit_first_header(157,b"a")), "link_or_unqualified_metadata"),
        ("missing_version", lambda: project(gz(tar(parts=entries()[:2]))), "required_members_or_eof"),
        ("invalid_limits", lambda: project(good, Limits(expanded=DEFAULT.expanded+1)), "limits_unqualified"),
        ("initial_other", lambda: authority("https://github.com/else",False), "asset_identity"),
        ("http_redirect", lambda: authority("http://"+REDIRECT_HOST+"/release",True), "redirect_authority"),
        ("wrong_host", lambda: authority("https://example.invalid/release",True), "redirect_authority"),
        ("suffix_host", lambda: authority("https://"+REDIRECT_HOST+".example.invalid/release",True), "redirect_authority"),
        ("port_override", lambda: authority("https://"+REDIRECT_HOST+":443/release",True), "redirect_authority"),
        ("userinfo", lambda: authority("https://user@"+REDIRECT_HOST+"/release",True), "redirect_authority"),
        ("fragment", lambda: authority("https://"+REDIRECT_HOST+"/release#x",True), "url_alphabet"),
        ("control_char", lambda: authority("https://"+REDIRECT_HOST+"/release\n",True), "url_alphabet"),
        ("encoded_control", lambda: authority("https://"+REDIRECT_HOST+"/%0a",True), "redirect_target"),
        ("relative_location", lambda: redirect_header([("Location","/release")]), "redirect_authority"),
        ("duplicate_location", lambda: redirect_header([("Location","x"),("Location","x")]), "redirect_location"),
        ("missing_length", lambda: body_headers([],3), "http_length_shape"),
        ("duplicate_length", lambda: body_headers([("Content-Length","3"),("Content-Length","3")],3), "http_length_shape"),
        ("wrong_length", lambda: body_headers([("Content-Length","2")],3), "http_length_identity"),
        ("chunked", lambda: body_headers([("Content-Length","3"),("Transfer-Encoding","chunked")],3), "http_framing"),
        ("range", lambda: body_headers([("Content-Length","3"),("Content-Range","bytes 0-2/3")],3), "http_framing"),
        ("encoding", lambda: body_headers([("Content-Length","3"),("Content-Encoding","gzip")],3), "http_content_encoding"),
        ("mime", lambda: body_headers([("Content-Length","3"),("Content-Type","text/html")],3), "http_content_type"),
    )

REFUSAL_IDS = (
    "gzip_truncation","gzip_concat","gzip_tail","gzip_crc","gzip_bad_magic",
    "expanded_cap","member_size_cap","member_count_cap","member_path_cap",
    "version_size_cap","version_type","version_ascii","tar_single_end","tar_bad_end",
    "tar_trailing","tar_alignment","member_padding","duplicate_root","duplicate_alias",
    "parent_file","unrooted","absolute","traversal","double_slash","backslash",
    "symlink","hardlink","device","fifo","pax","gnu_sparse","gnu_longname",
    "header_checksum","header_unknown_magic","header_numeric","gnu_extension","link_field",
    "missing_version","invalid_limits","initial_other","http_redirect","wrong_host","suffix_host",
    "port_override","userinfo","fragment","control_char","encoded_control","relative_location",
    "duplicate_location","missing_length","duplicate_length","wrong_length","chunked",
    "range","encoding","mime",
)

def run():
    if not __debug__:
        raise Refuse("synthetic_optimized")
    version_shape_control()
    gnu_control()
    unknown_version_control()
    require(authority(URL,False)[0] == "github.com")
    require(authority("https://"+REDIRECT_HOST+"/release?q=fixed",True)[0] == REDIRECT_HOST)
    body_headers([("Content-Length","3"),("Content-Type","application/octet-stream")],3)
    require(proxy_absent({}) is True)
    require(proxy_absent({"HTTPS_PROXY":"synthetic"}) is False)
    require(oom_unchanged({k: 1 for k in OOM_KEYS},{k: 1 for k in OOM_KEYS}) is True)
    require(oom_unchanged({k: 1 for k in OOM_KEYS},{k: 2 for k in OOM_KEYS}) is False)
    require(budget_ok(720,300,420) is True)
    require(budget_ok(719.99,300,420) is False)
    require(budget_ok(420,300,120) is True)
    require(budget_ok(419.99,300,120) is False)
    require(budget_ok(float("nan"),300,120) is False)
    require(budget_ok(float("inf"),300,120) is False)
    require(budget_ok(True,300,120) is False)
    cases=refusals()
    require(tuple(x[0] for x in cases) == REFUSAL_IDS)
    denied=0
    for _, call, code in cases:
        try:
            call()
        except Refuse as ex:
            require(ex.args == (code,))
            denied += 1
        else:
            raise Refuse("synthetic_refusal_missing")
    require(denied == len(REFUSAL_IDS) == 57)
    return {"synthetic_shape_controls": 17, "synthetic_refusals": denied, "acquisition_invocations": 0, "proof_credit": 0}
