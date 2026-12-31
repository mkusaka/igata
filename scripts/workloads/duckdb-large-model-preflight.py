#!/usr/bin/env python3
"""Tiny real generated ELF/link preflight for the scoped x86_64 large-model retry."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
CASE = 'generated_guest_calls_only_known_constructor_hooks'
TEST = 'duckdb-constructor-host-tests'


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def guest_tree(root):
    return {p.relative_to(root).as_posix(): sha(p)
            for p in sorted(root.rglob('*')) if p.is_file()}


def relocations(root):
    total = Counter()
    archives = []
    for p in sorted((root/'target').rglob('*.rlib')):
        log = subprocess.check_output(['readelf','-rW',str(p)],text=True)
        counts = Counter(line.split()[2] for line in log.splitlines()
                         if 'panic_bounds_check' in line and 'R_X86_64_' in line)
        total.update(counts)
        if counts:
            archives.append({'archive':p.name,'sha256':sha(p),'panic_bounds_check_relocations':dict(counts)})
    return {'counts':dict(total),'archives':archives}


def require(ok, reason):
    if not ok:
        raise RuntimeError(reason)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--igata-bin',type=Path,required=True)
    parser.add_argument('--work',type=Path,required=True)
    args=parser.parse_args()
    work=args.work.resolve()
    compiler=args.igata_bin.resolve(strict=True)
    work.mkdir(parents=True,exist_ok=False)
    normal,large=work/'normal',work/'large'
    normal.mkdir();large.mkdir()
    wat=ROOT/'scripts/workloads/duckdb-constructor-host.wat'
    script=ROOT/'scripts/workloads/duckdb-constructor-check.py'
    receipt={'status':'unverified','scope':'tiny emitted split generated constructor-host fixture, not real giant DuckDB constructor or SQL',
             'compiler_sha256':sha(compiler),'input_wat_sha256':sha(wat),'stages':{}}
    try:
        subprocess.run([str(compiler),'compile',str(wat),'-o',str(normal/'guest'),'--split-crates','2'],
                       check=True,cwd=ROOT)
        tests=normal/'guest/tests'
        tests.mkdir()
        for name in (TEST+'.rs','duckdb-init-host.rs','duckdb-loader-host.rs','duckdb-table-fixture.rs'):
            shutil.copyfile(ROOT/'scripts/workloads'/name,tests/name)
        shutil.copytree(normal/'guest',large/'guest')
        require(guest_tree(normal/'guest')==guest_tree(large/'guest'),'preflight source differs')
        receipt['generated_files']=guest_tree(normal/'guest')
        for case,root in [('ordinary',normal),('large_model',large)]:
            for stage in ['build','execute']:
                cmd=[sys.executable,str(script),'--work',str(root),'--stage',stage,
                     '--test-name',TEST,'--required-case',CASE,'--min-passed','8']
                if stage=='build':
                    cmd+=['--mold-single-thread']
                    if case=='large_model':cmd+=['--large-code-model']
                result=subprocess.run(cmd,cwd=ROOT)
                receipt['stages'][case+'_'+stage]={'exit':result.returncode}
                if (root/'diagnostics'/(stage+'.json')).is_file():
                    d=json.loads((root/'diagnostics'/(stage+'.json')).read_text())
                    receipt['stages'][case+'_'+stage]['diagnostic']=d
                require(result.returncode==0,case+' '+stage+' failed')
                if stage=='build':
                    require(d['mold_comment_observed'] is True, 'actual mold not observed')
                else:
                    require(d['required_case_passed'] is True,'required actual test missing')
        require(guest_tree(normal/'guest')==guest_tree(large/'guest'),'post-build generated sources differ')
        counts={'normal':relocations(normal),'large':relocations(large)}
        receipt['relocations']=counts
        require(counts['normal']['counts'].get('R_X86_64_GOTPCREL',0)>0,
                'ordinary tiny archive did not reproduce relevant GOT relocation type')
        require(counts['large']['counts'].get('R_X86_64_GOT64',0)>0 and
                counts['large']['counts'].get('R_X86_64_GOTPCREL',0)==0,
                'large model did not replace relevant displacement-limited relocations')
        receipt['status']='verified_small_actual_generated_large_code_model'
    except (RuntimeError, subprocess.SubprocessError, OSError, KeyError, ValueError) as error:
        receipt['failure_category']=type(error).__name__
        if isinstance(error,RuntimeError):
            receipt['reason']=str(error)
    finally:
        (work/'receipt.json').write_text(json.dumps(receipt,indent=2)+'\n')
        compact=dict(receipt)
        compact.pop('generated_files',None)
        print('IGATA_DUCKDB_LARGE_MODEL_PREFLIGHT '+json.dumps(compact,separators=(',',':')),flush=True)
    return int(receipt['status']=='unverified')


if __name__=='__main__':
    raise SystemExit(main())
