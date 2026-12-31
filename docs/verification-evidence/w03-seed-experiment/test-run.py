"""Strict negative controls for the reader/gates. They do not verify the implementation."""
import base64, importlib.util, json, os, tempfile, unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("seed_gate", HERE/"run.py")
gate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gate)

class Gates(unittest.TestCase):
    def test_materials(self):
        pins=json.loads((HERE/"materials-sha256.json").read_text())
        self.assertEqual(pins,{k:v for k,v in gate.manifest(HERE).items() if k!="materials-sha256.json"})
        data=base64.b64decode((HERE/"candidate.patch.b64").read_bytes().replace(b"\n",b""),validate=True)
        self.assertEqual(gate.digest(data),gate.PATCH)
        self.assertEqual(len(gate.EXPECTED),5)
        self.assertEqual(len(set(gate.TESTS)),4)

    def test_exact_names_and_summary(self):
        name=gate.TESTS[0]
        text=f"test {name} ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 63 filtered out; finished in 0.51s\n"
        self.assertEqual(gate.exact_test(name,text),{"name":name,"passed":1,"filtered":63})
        for bad in [text.replace(name,"other"),text.replace("... ok","... ignored"),text.replace("1 passed","0 passed"),text.replace("0 failed","1 failed"),text+text,""]:
            with self.subTest(bad=bad):
                with self.assertRaises(RuntimeError):
                    gate.exact_test(name,bad)

    def test_unchanged_generated_source(self):
        before={"src/lib.rs":"unchanged","Cargo.toml":"same"}
        after={**before,"src/main.rs":"exact"}
        gate.actual_guest(before,after,"exact")
        for bad in [{**after,"src/lib.rs":"patched"},{**after,"src/main.rs":"wrong"},{**after,"other":"extra"},{"src/main.rs":"exact"}]:
            with self.subTest(bad=bad):
                with self.assertRaises(RuntimeError):
                    gate.actual_guest(before,bad,"exact")

    def test_graph(self):
        crate=Path("/illustrative/guest")
        pkg={"name":"igata-guest","source":None,"manifest_path":str(crate/"Cargo.toml"),"dependencies":[]}
        self.assertEqual(gate.package_names(json.dumps({"packages":[pkg]}),crate),["igata-guest"])
        for data in [[],[pkg,pkg],[{**pkg,"source":"registry"}],[{**pkg,"manifest_path":"/elsewhere/Cargo.toml"}],[{**pkg,"dependencies":["proof-runtime"]}]]:
            with self.subTest(data=data):
                with self.assertRaises(RuntimeError):
                    gate.package_names(json.dumps({"packages":data}),crate)

    def test_fresh_binary_and_compact_status(self):
        with tempfile.TemporaryDirectory() as d:
            compiler=Path(d)/"igata"
            for log in ["","   Compiling unrelated v1.0 (x)"]:
                with self.assertRaises(RuntimeError):
                    gate.fresh_build(log,compiler)
            compiler.write_bytes(b"fixed"); compiler.chmod(0o700)
            digest=gate.fresh_build("    Compiling igata v0.1.0 (source)\n",compiler)
            gate.check_compiler(compiler,digest)
            with self.assertRaises(RuntimeError):
                gate.fresh_build("    Finished (fresh checkout not established)\n",compiler)
            compiler.write_bytes(b"changed")
            with self.assertRaises(RuntimeError):
                gate.check_compiler(compiler,digest)
        r={"status":"not_verified","exact_tests":[],"unexpected_private_path":"/not-a-deliverable"}
        out=json.loads(gate.report_summary(r))
        self.assertNotIn("unexpected_private_path",out)
        self.assertNotIn("assertions",out)
        r.update(configurations=5,assertions=50)
        self.assertEqual(json.loads(gate.report_summary(r))["assertions"],50)

    def test_projected_status_not_fresh(self):
        first=json.loads((HERE/"projected-first-stage.json").read_text())
        consumer=json.loads((HERE/"projected-consumer.json").read_text())
        self.assertNotEqual(first["ordinary_cargo_exit"],0)
        self.assertEqual(consumer["ordinary_cargo_consumer_exit"],0)
        self.assertEqual((consumer["provider_configurations_completed"],consumer["assertions_completed"]),(5,50))
        self.assertIn("not a freshly rebuilt candidate compiler",consumer["scope"])
        self.assertEqual(consumer["patch_sha256"],gate.PATCH)

if __name__=="__main__":
    unittest.main(verbosity=2)
