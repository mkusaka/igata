"""Offline regression tests for the scheduled, read-only recipe report."""

import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

import upstream


class Report(unittest.TestCase):
    def test_pins_and_output_validation(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)

            def write(name, content):
                (directory / name).mkdir()
                (directory / name / "igata.toml").write_text(content, encoding="utf-8")

            def pin(name, repo, rev):
                write(name, f'[source]\ngit = "https://github.com/{repo}"\nrev = "{rev}"\n')

            pin("a", "owner/a.git", "a" * 40)
            pin("b", "owner/a", "b" * 40)
            pin("c", "owner/b", "c" * 40)
            pin("d", "owner/c", "main")
            pin("e", "owner/../../bad", "d" * 40)
            write("f", "[source")
            write("local", "[build]")
            lookup = Mock(side_effect=["A" * 40, "untrusted\n::warning::data"])
            lines = "\n".join(upstream.report(directory, lookup))
            self.assertEqual(lookup.call_count, 2)
            for status in ("matches", "differs", "unavailable", "invalid pin",
                           "unsupported source", "invalid manifest"):
                self.assertEqual(lines.count(f"| {status} |"), 1)
            for leak in ("untrusted", "::warning", "../", "local", temp):
                self.assertNotIn(leak, lines)

    def test_source_metadata_types(self):
        digits = "1234567890123456789012345678901234567890"
        digest = "c" * 64
        pin = "A" * 40
        cases = {
            "numeric-pin": f'[source]\ngit = "https://github.com/owner/numeric"\nrev = {digits}\n',
            "empty-array": "source = []\n",
            "invalid-digest": "[source.sha256]\nfile = 123\n",
            "unknown-key": '[source]\nrevision = "main"\n',
            "local-digests": f'[source.sha256]\nfile = "{digest}"\n',
            "empty-table": "[source]\n",
            "valid-pin": f'[source]\ngit = "https://github.com/owner/valid.git"\nrev = "{pin}"\n',
        }
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            for name, content in cases.items():
                recipe = directory / name
                recipe.mkdir()
                (recipe / "igata.toml").write_text(content, encoding="utf-8")

            lookup = Mock(return_value=pin.lower())
            lines = list(upstream.report(directory, lookup))
            lookup.assert_called_once_with("owner/valid")
            self.assertEqual(
                [line for line in lines if line.startswith("| `")],
                [
                    "| `empty-array` | `-` | `-` | `-` | invalid manifest |",
                    "| `invalid-digest` | `-` | `-` | `-` | invalid manifest |",
                    "| `numeric-pin` | `owner/numeric` | `-` | `-` | invalid pin |",
                    "| `unknown-key` | `-` | `-` | `-` | invalid manifest |",
                    f"| `valid-pin` | `owner/valid` | `{pin.lower()}` | `{pin.lower()}` | matches |",
                ],
            )

    @patch("upstream.urllib.request.build_opener")
    def test_http_errors_and_timeouts_do_not_abort_other_recipes(self, connection):
        client = connection.return_value
        response = client.open.return_value.__enter__.return_value
        response.status = 429
        self.assertIsNone(upstream.github_head("owner/repo"))
        response.status = 200
        response.read.return_value = b"f" * 40 + b"\n"
        self.assertEqual(upstream.github_head("owner/repo"), "f" * 40)
        client.open.side_effect = TimeoutError
        self.assertIsNone(upstream.github_head("owner/repo"))
        self.assertEqual(client.open.return_value.__exit__.call_count, 2)


if __name__ == "__main__":
    unittest.main()
