#!/usr/bin/env python3
"""Read-only exact source/pinned-material and diagnostic synthetic acceptance."""
from pathlib import Path
import hashlib,json,subprocess,sys
import instrument,derive_driver,synthetic
ROOT=Path(__file__).resolve().parents[3]
MATERIAL=Path(__file__).resolve().parent
OLD=ROOT/'docs/verification-evidence/duckdb-constructors-opt-s-observed-plan'
TINY=ROOT/'docs/verification-evidence/duckdb-tiny-localization-plan'
SOURCE='a8850b26626e5afe6c6f59e39415cdbf00628122fe256cd08068c9a2e955f7f5'
def digest(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main(source):
    assert subprocess.check_output(['git','-C',source,'rev-parse','HEAD']).decode().strip()==SOURCE
    assert not subprocess.check_output(['git','-C',source,'status','--porcelain','--untracked-files=no']).decode().strip()
    assert digest(source/'scripts/workloads/duckdb-constructors.rs')==instrument.ORIGINAL
    pinned={'gate.py':'06694204ab8a290adbdfbc6cdae7fd2fc30a371afafe15802ae51a5e7249f090',
            'fixture.wat':'e0a3e0b540bcc535223a3485b12c684c148ba8dd9452fca4acf246c5f959a3b2',
            'fixture-plain.rs':instrument.TINY_ORIGINAL,
            'source-pins.json':'2dcb5fab4402d7a0fd402ccbb64f67f69fb71099125578e88a64a7a45d9db660'}
    assert all(digest(TINY/n)==h for n,h in pinned.items())
    pins=json.loads((TINY/'source-pins.json').read_text())
    assert pins['compiler_revision']==SOURCE and all(digest(source/n)==h for n,h in pins['source_files'].items())
    assert digest(ROOT/'docs/verification-evidence/duckdb-constructors-opt-s-observed-actual-failure.json')=='76b8f747459b2d8be9868c3fb014d7c50c9c03595a45ba8a379761cdc2d482a4'
    assert digest(ROOT/'docs/verification-evidence/duckdb-tiny-staged-localization-actual-success.json')=='3ed286de876aeb411ec4a52cf2277570c8d61522d7e0c60d63b51bd3c4027b51'
    assert digest(OLD/'driver.py')==derive_driver.OLD_SHA and derive_driver.derive((OLD/'driver.py').read_text()).encode()==(MATERIAL/'driver.py').read_bytes()
    res=synthetic.run((source/'scripts/workloads/duckdb-constructors.rs').read_bytes(),(TINY/'fixture-plain.rs').read_bytes())
    assert res=={'status':'source_and_parser_controls_only','accepted':9,'refused':48,'actual_native':0,'giant_sha256':'cd98505d3981acd8958d632ce250fed53123035c43c4224f491a0dd9c2cb6604','tiny_sha256':'a7eaae50994dc3f44b4c1003e0072203c8f053bb2a45ca56630e3f07075a0b00','site_count':33,'original_assertions':19,'original_unwraps':13,'original_panic':1}
    print('IGATA_DUCKDB_GIANT_DIAG_PREFLIGHT '+json.dumps(res,separators=(',',':')),flush=True)
if __name__=='__main__':main(Path(sys.argv[1]).resolve())
