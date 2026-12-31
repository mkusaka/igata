#!/usr/bin/env python3
"""Synthetic runner receipt gates: no Kani proof executed."""
import contextlib,io,json,pathlib,subprocess,tempfile,types,unittest
from unittest.mock import patch
from signed_rem import run_kani,NAMES,LABELS,digest
from test_results import log

class SignedRemGate(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory(prefix="igata-rem-gate-")
        self.addCleanup(self.tmp.cleanup)
        self.out=pathlib.Path(self.tmp.name)
        self.case=self.out/"i32_rem_s";self.case.mkdir()
        hashes={}
        for n in NAMES:
            f=self.case/f"{n}.rs";f.write_text(n)
            hashes[f.name]=digest(f.read_bytes())
        self.evidence={"status":"prepared_not_verified","operators":{"i32_rem_s":{"candidates":hashes}}}
        (self.out/"generation.json").write_text(json.dumps(self.evidence))
    def fake(self,name,wrong=False,undetermined=False,cover_count=5):
        props=[("SUCCESS" if name=="positive" else "FAILURE", LABELS[0]),
                ("SUCCESS",LABELS[1])]
        if wrong:props[0]=("FAILURE","some other assertion")
        if undetermined:props.append(("UNDETERMINED","unknown"))
        props.extend(("SATISFIED",f"cover-{n}") for n in range(cover_count))
        return subprocess.CompletedProcess([],0 if name=="positive" else 1,
            log(props,name=="positive").encode())
    def run_with(self,maker,variants=NAMES,fail=False):
        def execute(argv,**kwargs):return maker(pathlib.Path(argv[1]).stem)
        with patch("signed_rem.subprocess.check_output",return_value="Kani 0.69.0"),patch("signed_rem.subprocess.run",side_effect=execute):
            with contextlib.redirect_stdout(io.StringIO()):
                args=types.SimpleNamespace(output=self.out,variant=variants)
                if fail:
                    with self.assertRaises(RuntimeError):run_kani(args,self.evidence)
                else:run_kani(args,self.evidence)
        return json.loads((self.out/"kani_progress.json").read_text())
    def test_all_exact_results(self):
        result=self.run_with(self.fake)
        self.assertEqual(result["status"],"bounded_model_check_passed")
        self.assertTrue((self.out/"kani_evidence.json").is_file())
        for n,r in result["runs"]["i32_rem_s"].items():
            self.assertEqual(r["status"],"accepted")
            self.assertEqual(r["raw_log_sha256"],digest((self.case/f"{n}.kani.log").read_bytes()))
            self.assertEqual(json.loads((self.case/f"{n}.kani.receipt.json").read_text()),r)
    def test_timeout_records_raw_and_continues(self):
        def maker(name):
            if name=="positive":raise subprocess.TimeoutExpired("kani",180,output=b"partial raw")
            return self.fake(name)
        result=self.run_with(maker,fail=True)
        self.assertEqual(result["status"],"failed")
        rows=result["runs"]["i32_rem_s"]
        self.assertEqual(rows["positive"]["status"],"timeout")
        self.assertEqual((self.case/"positive.kani.log").read_bytes(),b"partial raw")
        self.assertEqual(rows["positive"]["raw_log_sha256"],digest(b"partial raw"))
        self.assertTrue(all(rows[n]["status"]=="accepted" for n in NAMES[1:]))
        self.assertFalse((self.out/"kani_evidence.json").exists())
    def test_wrong_assertion_and_missing_cover_reject(self):
        def maker(name):
            return self.fake(name,wrong=name=="wrong_value",cover_count=4 if name=="wrong_fuel" else 5)
        result=self.run_with(maker,fail=True)
        rows=result["runs"]["i32_rem_s"]
        self.assertEqual(rows["wrong_value"]["status"],"rejected")
        self.assertEqual(rows["wrong_fuel"]["status"],"rejected")
        self.assertEqual(rows["wrong_zero"]["status"],"accepted")
        self.assertFalse((self.out/"kani_evidence.json").exists())
    def test_undetermined_and_digest_reject(self):
        (self.case/"wrong_overflow_pair.rs").write_text("changed")
        def maker(name):return self.fake(name,undetermined=name=="positive")
        result=self.run_with(maker,fail=True)
        rows=result["runs"]["i32_rem_s"]
        self.assertEqual(rows["positive"]["status"],"rejected")
        self.assertEqual(rows["wrong_overflow_pair"]["reason"],"candidate digest mismatch")
        self.assertEqual(rows["wrong_fuel"]["status"],"accepted")
    def test_subset_cannot_claim_full(self):
        result=self.run_with(self.fake,variants=("positive",))
        self.assertEqual(result["status"],"partial_accepted")
        self.assertFalse((self.out/"kani_evidence.json").exists())

if __name__=="__main__":unittest.main()
