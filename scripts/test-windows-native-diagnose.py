"""Synthetic observer controls; no native execution claimed."""
import importlib.util,json
from pathlib import Path
import unittest
spec=importlib.util.spec_from_file_location("diagnose",Path(__file__).with_name("windows-native-diagnose.py"))
d=importlib.util.module_from_spec(spec)
spec.loader.exec_module(d)
class Reports(unittest.TestCase):
    def test_failure_stdout(self):
        raw=b"test build::one ... FAILED\nthread 'build::one' panicked at src/build.rs:123:4:\nassertion failed: path.exists()\nleft: 1\nright: 2"
        line=d.failure_summary("igata-run",101,raw,b"")
        item=json.loads(line.split(" ",1)[1])
        self.assertEqual(item["failed_tests"],["build::one"])
        self.assertIn("assertion failed: path.exists()",item["failure_assertions"])
        self.assertIn("panic build::one at build.rs:123:4",item["failure_assertions"])
    def test_redaction_and_bound(self):
        raw=b"test case ... FAILED\nleft: C:\\Users\\test\\hidden\nright: /home/example/private\nassertion failed: C:\\Users\\test\\secret\n"
        line=d.failure_summary("igata-run",101,raw,b"")
        self.assertNotIn("Users",line);self.assertNotIn("/home/",line);self.assertNotIn("secret",line)
        raw=b"\n".join(f"assertion failed: {i} ".encode()+b"x"*400 for i in range(100))
        self.assertLessEqual(len(d.failure_summary("igata-run",101,raw,b"").encode()),4096)
if __name__=="__main__":unittest.main()
