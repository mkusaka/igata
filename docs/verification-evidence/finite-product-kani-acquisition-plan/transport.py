"""NEW acquisition-only official exact asset transport; no Kani/install.

One fixed public GitHub asset, optional single HTTPS redirect only to the
GitHub-documented release-assets host. No proxy override, credentials,
cookies, redirect-derived further authority, arbitrary requests, retry,
or redirect URL/content in receipts. Any configured proxy requirement is
an explicit stop, not a request to bypass it.
"""
import hashlib
import http.client
import os
import re
import ssl
import stat
from urllib.parse import urlsplit
from inventory import Refuse, bad

URL = "https://github.com/model-checking/kani/releases/download/kani-0.69.0/kani-0.69.0-x86_64-unknown-linux-gnu.tar.gz"
REDIRECT_HOST = "release-assets.githubusercontent.com"
EXPECTED_BYTES = 147746725
EXPECTED_SHA = "1e1085ea784c153027bc0160b37fc530efbebad31751158f2a8063684de23e35"
CHUNK = 65536

def authority(url, redirect):
    if type(url) is not str or not 1 <= len(url) <= 8192:
        bad("url_shape")
    if any(not 33 <= ord(c) <= 126 for c in url) or "\\" in url or "#" in url:
        bad("url_alphabet")
    try:
        p = urlsplit(url)
        host = REDIRECT_HOST if redirect else "github.com"
        # Literal exact scheme+netloc, no alternate spelling/port/userinfo.
        if p.scheme != "https" or p.netloc != host or p.hostname != host or p.port is not None:
            bad("redirect_authority")
        if p.username is not None or p.password is not None or p.fragment or not p.path.startswith("/"):
            bad("redirect_shape")
        if not redirect and url != URL:
            bad("asset_identity")
        if not p.path or p.path == "/" or re.search(r"(?i)%0[0-9a-f]|%1[0-9a-f]|%7f", p.path + "?" + p.query):
            bad("redirect_target")
        return host, p.path + ("?" + p.query if p.query else "")
    except ValueError:
        bad("url_shape")

def values(headers, name):
    return [v for k, v in headers if k.lower() == name]

def body_headers(headers, count=EXPECTED_BYTES):
    # Strict exact HTTP body framing; no ranges or transport coding.
    lengths = values(headers, "content-length")
    if len(lengths) != 1 or not re.fullmatch(r"(?:0|[1-9][0-9]{0,11})", lengths[0]):
        bad("http_length_shape")
    if int(lengths[0]) != count:
        bad("http_length_identity")
    if values(headers, "transfer-encoding") or values(headers, "content-range"):
        bad("http_framing")
    enc = values(headers, "content-encoding")
    if enc not in ([], ["identity"]):
        bad("http_content_encoding")
    mime = values(headers, "content-type")
    if mime and mime not in (["application/octet-stream"], ["application/gzip"], ["application/x-gzip"]):
        bad("http_content_type")

def redirect_header(headers):
    v = values(headers, "location")
    if len(v) != 1:
        bad("redirect_location")
    authority(v[0], True)
    return v[0]

def proxy_absent(env):
    return not any(
        key.lower() in ("http_proxy", "https_proxy", "all_proxy")
        and bool(value) for key, value in env.items()
    )

def same_regular(st):
    return stat.S_ISREG(st.st_mode) and st.st_nlink == 1 and st.st_size == EXPECTED_BYTES

def fetch_archive(path, check):
    # check() performs live resource and absolute phase checks, returns
    # remaining seconds. An enclosing POSIX interval timer and provider
    # outer timeout are also required. Do not certify DNS/TLS physically
    # interruptible at every implementation point.
    if not proxy_absent(os.environ):
        bad("proxy_boundary_unqualified")
    if any(os.environ.get(key) for key in ("SSL_CERT_FILE", "SSL_CERT_DIR", "HTTPS_CA_BUNDLE", "REQUESTS_CA_BUNDLE", "CURL_CA_BUNDLE")):
        bad("custom_tls_authority_unqualified")
    context = ssl.create_default_context()
    if not context.check_hostname or context.verify_mode != ssl.CERT_REQUIRED:
        bad("tls_context")
    current = URL
    redirected = False
    connection = None
    response = None
    try:
        while True:
            host, target = authority(current, redirected)
            remaining = check()
            connection = http.client.HTTPSConnection(host, timeout=min(10.0, remaining), context=context)
            connection.request("GET", target, headers={
                "Accept": "application/octet-stream",
                "Accept-Encoding": "identity",
                "Connection": "close",
                "User-Agent": "igata-finite-acquisition-metadata/1",
            })
            response = connection.getresponse()
            check()
            headers = response.getheaders()
            if response.status in (301, 302, 303, 307, 308):
                if redirected:
                    bad("redirect_limit")
                current = redirect_header(headers)
                response.close()
                connection.close()
                response = connection = None
                redirected = True
                continue
            if response.status != 200:
                bad("http_status")
            if not redirected:
                # Direct response to the exact GitHub URL is also same
                # authority; there was no redirect.
                authority(current, False)
            body_headers(headers)
            break
        digest = hashlib.sha256()
        count = 0
        flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW
        fd = os.open(path, flags, 0o600)
        with os.fdopen(fd, "wb") as out:
            while True:
                check()
                part = response.read(min(CHUNK, EXPECTED_BYTES - count + 1))
                check()
                if not part:
                    break
                if type(part) is not bytes or count + len(part) > EXPECTED_BYTES:
                    bad("archive_compressed_overflow")
                if out.write(part) != len(part):
                    bad("archive_write_incomplete")
                digest.update(part)
                count += len(part)
            if count != EXPECTED_BYTES or digest.hexdigest() != EXPECTED_SHA:
                bad("archive_compressed_identity")
            out.flush()
            os.fsync(out.fileno())
            if not same_regular(os.fstat(out.fileno())):
                bad("archive_file_identity")
        check()
        return {
            "body_bytes": count, "body_sha256": digest.hexdigest(),
            "http_body_complete": True, "one_release_asset_redirect": redirected,
        }
    except (OSError, http.client.HTTPException, ssl.SSLError, ValueError):
        # No raw remote errors/header values, signed query or URLs.
        bad("acquisition_transport_unqualified")
    finally:
        if response is not None:
            response.close()
        if connection is not None:
            connection.close()
