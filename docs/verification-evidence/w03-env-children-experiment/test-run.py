"""Fail-closed controls for the experiment. Not evidence that the guest passed."""
import base64, hashlib, importlib.util, json, unittest
from pathlib import Path
HERE=Path(__file__).resolve().parent
spec=importlib.util.spec_from_file_location("w03_children",HERE/"run.py")
mod=importlib.util.module_from_spec(spec);spec.loader.exec_module(mod)

class Gates(unittest.TestCase):
    def test_inert_material_pins(self):
        record=json.loads((HERE/"materials-sha256.json").read_text())
        self.assertEqual(record,{p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in HERE.iterdir() if p.is_file() and p.name!="materials-sha256.json"})
        data=base64.b64decode((HERE/"candidate.patch.b64").read_bytes().replace(b"\n",b""),validate=True)
        self.assertEqual(hashlib.sha256(data).hexdigest(),mod.PATCH)
    def test_only_single_alias_can_be_mutated(self):
        good=b'(export "left" (instance $left))\n(export "right" (instance $right))'
        self.assertEqual(mod.alias_mutant(good),b'(export "left" (instance $left))\n(export "right" (instance $left))')
        for bad in [b"",good+good,mod.alias_mutant(good),good+mod.alias_mutant(good)]:
            with self.assertRaises(RuntimeError):mod.alias_mutant(bad)
    def test_only_targeted_runtime_failure_is_accepted(self):
        stderr='thread \'main\' (12) panicked at src/main.rs:24:5:\nassertion \x60left == right\x60 failed\n  left: Ok(Some(List([String("before"), String("λ🍉"), String(""), String("a\\0b")])))\n right: Ok(Some(List([])))'
        mod.expected_panic(101,stderr)
        for rc,line in [(0,stderr),(1,stderr),(-6,stderr),(101,"build failed"),(101,stderr.replace("24:","29:")),(101,stderr.replace("λ🍉","wrong")),(101,stderr.replace("right: Ok","right: Err"))]:
            with self.assertRaises(RuntimeError):mod.expected_panic(rc,line)
    def test_historical_receipt_is_not_fresh(self):
        d=json.loads((HERE/"existing-compiler-receipt.json").read_text())
        self.assertEqual(d["status"],"actual_existing_compiler_passed")
        self.assertEqual((d["assertions"],d["recorded_host_calls"],d["children"]),(26,4,2))
        self.assertEqual(d["input_sha256"],mod.WAT);self.assertEqual(d["downstream_driver_sha256"],mod.DRIVER)
        self.assertIn("No current compiler rebuild",d["scope"])
if __name__=="__main__":unittest.main(verbosity=2)
