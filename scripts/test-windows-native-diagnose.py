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
    def test_output_path_shape_exact_and_missing(self):
        prefix="test output::tests::nested_crates_and_publish_rollback ... "
        row="IGATA_OUTPUT_PATH_SHAPE root_verbatim=true old_join_has_parent=false raw_has_parent=true\n"
        self.assertEqual(d.output_shape(prefix+row),{"root_verbatim":True,"old_join_has_parent":False,"raw_has_parent":True})
        self.assertEqual(d.output_shape(row.replace("raw_has_parent=true","raw_has_parent=false"))["raw_has_parent"],False)
        for value in ("",row+row,row.replace("true","unknown",1),row.rstrip()+" host-path\n"):
            with self.assertRaises(ValueError):d.output_shape(value)
    def test_redaction_and_bound(self):
        raw=b"test case ... FAILED\nleft: C:\\Users\\test\\hidden\nright: /home/example/private\nassertion failed: C:\\Users\\test\\secret\n"
        line=d.failure_summary("igata-run",101,raw,b"")
        self.assertNotIn("Users",line);self.assertNotIn("/home/",line);self.assertNotIn("secret",line)
        raw=b"\n".join(f"assertion failed: {i} ".encode()+b"x"*400 for i in range(100))
        self.assertLessEqual(len(d.failure_summary("igata-run",101,raw,b"").encode()),4096)
if __name__=="__main__":unittest.main()
