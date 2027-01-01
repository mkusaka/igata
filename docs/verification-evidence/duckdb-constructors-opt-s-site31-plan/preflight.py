#!/usr/bin/env python3
"""Strict preflight of public source, prior structured evidence and pure controls."""
import hashlib,json,re,subprocess,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[3]
MATERIAL=Path(__file__).resolve().parent
LOCALIZED=ROOT/'docs/verification-evidence/duckdb-constructors-opt-s-localized-plan'
QUALIFIED=ROOT/'docs/verification-evidence/duckdb-site31-tiny-qualification-v2-plan'
SOURCE='a8850b26626e5afe6c6f59e39415cdbf00628122fe256cd08068c9a2e955f7f5'
def req(ok,code):
    if not ok:raise ValueError(code)
def sha(b):return hashlib.sha256(b).hexdigest()
def unique(items):
    obj=dict(items);req(len(obj)==len(items),'duplicate_json_key');return obj
def load(p):
    req(p.is_file() and not p.is_symlink() and p.resolve()==p.absolute() and p.stat().st_size<2*1024**2,'public_file_identity')
    return json.loads(p.read_text(),object_pairs_hook=unique)
def pinned(base,name,digest):
    p=base/name
    req(not name.startswith('/') and '..' not in Path(name).parts and p.is_file() and not p.is_symlink() and p.resolve()==p.absolute() and p.resolve().is_relative_to(base.resolve()) and p.stat().st_size<2*1024**2,'pinned_file_type')
    req(sha(p.read_bytes())==digest,'pinned_file_digest')
def main(source):
    req(__debug__,'synthetic_assertions_required')
    req(subprocess.check_output(['git','-C',str(source),'rev-parse','HEAD'],text=True).strip()==SOURCE
        and subprocess.check_output(['git','-C',str(source),'status','--porcelain','--untracked-files=no'],text=True)=='','exact_source_revision')
    core=load(MATERIAL/'material-core.json');manifest=load(MATERIAL/'materials-sha256.json')
    req(set(core)=={'README.md','source-pins.json','site31_overlay.py','site31_return_gate.py','site31_budget.py','companion_probe.py','synthetic_focused.py','derive_focused_driver.py','driver.py','preflight.py','synthetic-plan.json'},'core_exact_inventory')
    req(set(manifest)==set(core)|{'material-core.json','workflow.yml'} and all(manifest[k]==core[k] for k in core) and {p.name for p in MATERIAL.iterdir()}==set(manifest)|{'materials-sha256.json'},'material_exact_inventory')
    for n,h in manifest.items():pinned(MATERIAL,n,h)
    pins=load(MATERIAL/'source-pins.json')
    req(pins['source_revision']==SOURCE and len(pins['source_files'])==19 and len(pins['control_files'])==56,'exact_input_inventory')
    for n,h in pins['source_files'].items():pinned(source,n,h)
    for n,h in pins['control_files'].items():pinned(ROOT,n,h)
    old=load(ROOT/pins['prior_giant_failure']['path'])
    req(old['status']=='actual_giant_constructor_failure_localized_unaccepted' and old['provider']['run_id']==53055436856 and old['source_anchor']['first_failed_site']==31 and old['source_anchor']['original_line']==115 and old['interpretation']['original_oracle_accepted'] is False,'prior_giant_failure_scope')
    last=[x['object'] for x in old['official_compact_records'] if x['tag']=='IGATA_DUCKDB_GIANT_DIAG_COMPLETE']
    req(len(last)==1 and last[0]['official_wasm_sha256']==pins['prior_giant_failure']['wasm_sha256'] and last[0]['original_tiny_accepted'] is True,'prior_wasm_pin')
    tiny=load(ROOT/pins['qualified_tiny_receipt']['path'])
    req(tiny['status']=='tiny_result_qualification_pass' and tiny['provider']['run_id']==53079599667 and tiny['provider']['job_id']==164365915606 and tiny['provider']['conclusion']=='success'
        and tiny['production_changed'] is False and tiny['giant_cause_known'] is False,'actual_tiny_qualification')
    summary=[x['object'] for x in tiny['compact_records'] if x['tag']=='IGATA_SITE31_COMPLETE']
    req(len(summary)==1 and summary[0]['receipt_sha256']==pins['qualified_tiny_receipt']['reported_receipt_sha256']
        and summary[0]['status']=='tiny_result_qualification_pass' and summary[0]['original_cases']==8
        and summary[0]['same_helper_positive']==1 and summary[0]['same_helper_intended_mutants']==3
        and summary[0]['companion_cases']==3 and summary[0]['ordinary_positive']==1 and summary[0]['intended_false_empty_result_controls']==2
        and summary[0]['actual_giant'] is False and summary[0]['helper_sha256']=='4a3d31e60e8843815bb01da846239ec006a2546c5f30fddc1ed654b20af59419'
        and summary[0]['generated_sha256']=='4bb2fde07e1dd1ca9643cd68cb0b0b3a9982741e772b8dc7ca206b00bc25b777','prior_tiny_actual_scope')
    cases=[x['object'] for x in tiny['compact_records'] if x['tag']=='IGATA_SITE31_RESULT']
    req([(x['case'],x['exit'],x['marker']['event'],x['marker']['count'],x['marker']['variant'],x['marker']['returned_observed']) for x in cases]==[
        ('site31_bulk_empty',0,'returned_ok',0,None,True),('site31_pair_nonempty',101,'returned_ok',2,None,True),('site31_indirect_err',101,'returned_err',None,'UninitializedElement',True)]
        and all(x['binary_sha256']==summary[0]['companion_binary_sha256'] for x in cases),'prior_tiny_result_shape')
    req((source/'scripts/duckdb-wasm-abi.sh').read_text().count(pins['archive_sha512'])==1,'archive_public_source_pin')
    import derive_focused_driver
    req(derive_focused_driver.derive((LOCALIZED/'driver.py').read_text()).encode()==(MATERIAL/'driver.py').read_bytes(),'exact_driver_derivation')
    import site31_overlay
    overlay,sites,identity=site31_overlay.render((source/'scripts/workloads/duckdb-constructors.rs').read_bytes())
    req(len(sites)==33 and identity['new_localized_sha256']=='36cedc1afdf59281f862b503ff1704c780dce0a9818c49a92fbfe10db06a7d77','overlay_identity')
    plan=load(MATERIAL/'synthetic-plan.json')
    def check(name,script,args,tag,expected):
        result=subprocess.run([sys.executable,'-B',str(script),*args],cwd=ROOT,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=90)
        req(result.returncode==0 and len(result.stdout)<=8192 and len(result.stderr)<=8192,'synthetic_gate')
        rows=[x for x in result.stdout.splitlines() if x.startswith(tag.encode()+b' ')]
        req(len(rows)==1 and json.loads(rows[0].split(b' ',1)[1])==expected,'synthetic_result_shape')
        return {'name':name,'exit':0,'stdout_sha256':sha(result.stdout),'stderr_sha256':sha(result.stderr)}
    result=[
        check('qualified_tiny_materials',QUALIFIED/'test_site31_materials.py',[],'IGATA_SITE31_SYNTHETIC',plan['qualified_tiny_materials']),
        check('qualified_tiny_guard',QUALIFIED/'test_site31_guard.py',[],'IGATA_SITE31_GUARD_SYNTHETIC',plan['qualified_tiny_guard']),
        check('focused_binding_and_budget',MATERIAL/'synthetic_focused.py',[str(source)],'IGATA_DUCKDB_GIANT_SITE31_PREFLIGHT',plan['focused'])]
    print('IGATA_DUCKDB_GIANT_SITE31_HARD_PREFLIGHT '+json.dumps({'status':'hard_preflight_pass','source_revision':SOURCE,'manifest_sha256':sha((MATERIAL/'materials-sha256.json').read_bytes()),'checks':result,'expected_synthetic':plan,'actual_native':0,'actual_giant':0},sort_keys=True,separators=(',',':')),flush=True)
if __name__=='__main__':
    try:main(Path(sys.argv[1]).resolve(strict=True))
    except (ValueError,TypeError,KeyError,OSError,AssertionError,subprocess.SubprocessError) as exc:
        print('IGATA_DUCKDB_GIANT_SITE31_PREFLIGHT_FAILED '+json.dumps({'status':'unaccepted','class':type(exc).__name__},separators=(',',':')),flush=True)
        raise SystemExit(1)
