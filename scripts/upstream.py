"""Report differences between pinned recipe revisions and public GitHub HEADs."""

import argparse
import http.client
import json
import re
import tomllib
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "recipes"
REPO = re.compile(r"https://github\.com/([a-zA-Z0-9-]+/[a-zA-Z0-9_][a-zA-Z0-9._-]*?)(?:\.git)?")
SHA = re.compile("[a-fA-F0-9]{40}")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def github_head(repo):
    """Read a bare SHA. Never follow redirects or request the repository tree."""
    request = urllib.request.Request(
        f"https://api.github.com/repos/{repo}/commits/HEAD",
        headers={
            "Accept": "application/vnd.github.sha",
            "User-Agent": "igata-recipe-monitor",
        },
    )
    try:
        with urllib.request.build_opener(NoRedirect).open(request, timeout=12) as response:
            if response.status == 200:
                return response.read(64).decode("ascii").strip()
    except urllib.error.HTTPError as error:
        error.close()
    except (OSError, http.client.HTTPException, UnicodeError):
        pass
    return None


def report(directory, lookup):
    heads = {}
    rows = []
    for manifest in sorted(directory.glob("*/igata.toml")):
        name = manifest.parent.name
        if not re.fullmatch(r"[a-zA-Z0-9_.-]+", name):
            name = "unnamed"
        try:
            with manifest.open("rb") as stream:
                source = tomllib.load(stream).get("source", {})
        except (ValueError, OSError):
            rows.append((name, "-", "-", "-", "invalid manifest"))
            continue
        if not isinstance(source, dict) or source.keys() - {"git", "rev", "sha256"}:
            rows.append((name, "-", "-", "-", "invalid manifest"))
            continue
        digests = source.get("sha256", {})
        if not isinstance(digests, dict) or not all(
            isinstance(digest, str) for digest in digests.values()
        ):
            rows.append((name, "-", "-", "-", "invalid manifest"))
            continue
        url = source.get("git")
        rev = source.get("rev")
        if url is None and rev is None:
            continue
        match = REPO.fullmatch(url) if isinstance(url, str) else None
        if not match:
            rows.append((name, "-", "-", "-", "unsupported source"))
            continue
        repo = match[1]
        if not isinstance(rev, str) or not SHA.fullmatch(rev):
            rows.append((name, repo, "-", "-", "invalid pin"))
            continue
        pin = rev.lower()
        if repo not in heads:
            value = lookup(repo)
            heads[repo] = value.lower() if isinstance(value, str) and SHA.fullmatch(value) else None
        head = heads[repo]
        if head is None:
            rows.append((name, repo, pin, "-", "unavailable"))
        else:
            status = "matches" if head == pin else "differs"
            rows.append((name, repo, pin, head, status))
    yield "## Recipe source revisions"
    yield ""
    yield "| Recipe | Repository | Pinned | Default branch | Status |"
    yield "| --- | --- | --- | --- | --- |"
    for name, repo, pin, head, status in rows:
        yield f"| `{name}` | `{repo}` | `{pin}` | `{head}` | {status} |"
    yield ""
    yield "Differences do not imply that a release or security fix is available."
    yield "Review changes before updating any source or lock file."


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture", type=Path, help="offline JSON map of owner/repo to HEAD SHA")
    args = parser.parse_args()
    lookup = github_head
    if args.fixture:
        fixture = json.loads(args.fixture.read_text(encoding="utf-8"))
        if not isinstance(fixture, dict):
            parser.error("expected a JSON object")
        lookup = fixture.get
        print("**Offline fixture data**\n")
    for line in report(ROOT, lookup):
        print(line)


if __name__ == "__main__":
    main()
