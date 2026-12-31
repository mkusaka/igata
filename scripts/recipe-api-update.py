#!/usr/bin/env python3
"""Exercise a deliberately reviewed local C API update; never modify recipes or publish."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile

ROOT = Path(__file__).resolve().parents[1]
INPUTS = ['add.c', 'add.h', 'igata.toml', 'igata.lock', 'smoke.rs']


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def tree(path):
    return {p.relative_to(path).as_posix(): sha(p)
            for p in sorted(path.rglob('*')) if p.is_file()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--igata-bin', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True,
                        help='fresh independent output directory')
    args = parser.parse_args()
    binary = args.igata_bin.resolve(strict=True)
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    logs = out / 'logs'
    logs.mkdir()
    env = dict(os.environ, CARGO_NET_OFFLINE='true',
               CARGO_TARGET_DIR=str(out / 'cargo-target'))
    original = ROOT / 'recipes/add'
    original_hashes = {name: sha(original / name) for name in INPUTS}
    baseline, changed = out / 'baseline', out / 'changed'
    baseline.mkdir()
    for name in INPUTS:
        shutil.copyfile(original / name, baseline / name)
    stage = {}
    evidence = {
        'status': 'in_progress', 'scope': __doc__,
        'compiler_sha256': sha(binary), 'original_inputs': original_hashes,
        'stages': stage,
    }

    def persist():
        (out / 'evidence.json').write_text(json.dumps(evidence, indent=2) + '\n')

    def run(name, expected, *command):
        log = logs / (name + '.log')
        with log.open('wb') as f:
            r = subprocess.run([str(binary), *command], cwd=out, env=env,
                               stdout=f, stderr=subprocess.STDOUT, timeout=120)
        stage[name] = {'args': list(command), 'exit': r.returncode, 'log_sha256': sha(log)}
        persist()
        print(f'{name}: exit {r.returncode}', flush=True)
        if r.returncode != expected:
            raise RuntimeError(f'{name}: expected exit {expected}')
        return log.read_text()

    def require(condition, message):
        if not condition:
            raise RuntimeError(message)

    try:
        run('baseline_build', 0, 'build', '--locked', 'baseline/igata.toml')
        work = 'target/igata/igata-add'
        shutil.copyfile(baseline / work / 'api.json', baseline / 'api.json')
        run('baseline_no_drift', 0, 'api-diff', 'baseline/igata.toml')
        changed.mkdir()
        for name in [*INPUTS, 'api.json']:
            shutil.copyfile(baseline / name, changed / name)
        # One removed declaration, one changed C parameter type, one added
        # declaration. All sources and the new Rust test belong to this fixture.
        (changed / 'add.h').write_text(
            'unsigned add(unsigned a, unsigned b);\n'
            'double scale(double x, double factor);\n'
            'unsigned increment(unsigned value);\n')
        (changed / 'add.c').write_text(
            '#include "add.h"\n'
            'unsigned add(unsigned a, unsigned b) { return a + b; }\n'
            'double scale(double x, double factor) { return x * factor; }\n'
            'unsigned increment(unsigned value) { return value + 1; }\n')
        (changed / 'smoke.rs').write_text(
            'use igata_add::{Instance, Limits, bindings::*};\n\n'
            '#[test]\nfn typed_bindings_after_api_review() {\n'
            '    let mut vm = Instance::new((), Limits::default()).unwrap();\n'
            '    assert_eq!(call_add(&mut vm, u32::MAX, 2).unwrap(), 1);\n'
            '    assert_eq!(call_scale(&mut vm, -1.5, 2.0).unwrap(), -3.0);\n'
            '    assert_eq!(call_increment(&mut vm, 41).unwrap(), 42);\n}\n')
        manifest = (changed / 'igata.toml').read_text()
        for name in ('add.c', 'add.h', 'smoke.rs'):
            manifest, count = re.subn(rf'"{re.escape(name)}" = "[0-9a-f]{{64}}"',
                                      f'"{name}" = "{sha(changed / name)}"', manifest)
            require(count == 1, 'missing exact declared input hash')
        manifest = manifest.replace('"add", "scale", "status"', '"add", "scale", "increment"')
        manifest = manifest.replace('errors = ["status"]\n', '')
        (changed / 'igata.toml').write_text(manifest)
        drift = run('changed_api_diff', 1, 'api-diff', 'changed/igata.toml')
        expected = {'- FunctionDecl:status', '~ FunctionDecl:scale', '+ FunctionDecl:increment'}
        require({line for line in drift.splitlines() if line.startswith(('- ', '~ ', '+ '))} == expected
                and 'API drift' in drift, 'missing exact changed declaration markers')
        evidence['drift_markers'] = sorted(expected)
        stale = run('changed_stale_lock', 1, 'build', '--locked', 'changed/igata.toml')
        require('igata.lock differs from recipe inputs' in stale and
                sha(changed / 'igata.lock') == sha(baseline / 'igata.lock'),
                'stale lock not preserved/rejected')
        run('reviewed_build', 0, 'build', 'changed/igata.toml')
        require(sha(changed / 'igata.lock') != sha(baseline / 'igata.lock'), 'missing reviewed lock update')
        shutil.copyfile(changed / work / 'api.json', changed / 'api.json')
        run('reviewed_no_drift', 0, 'api-diff', 'changed/igata.toml')
        crate = changed / work / 'crate'
        before = tree(crate)
        run('reviewed_generate', 0, 'generate', 'changed/igata.toml')
        require(tree(crate) == before, 'regenerated crate differs from reviewed build')
        test = run('reviewed_test', 0, 'test', '--locked', 'changed/igata.toml')
        require('test typed_bindings_after_api_review ... ok' in test
                and '1 passed; 0 failed' in test, 'missing actual generated integration test')
        run('reviewed_package', 0, 'package', '--locked', 'changed/igata.toml')
        package = out / 'cargo-target/package/igata-add-0.1.0.crate'
        with tarfile.open(package, 'r:gz') as archive:
            files = {m.name: m for m in archive.getmembers() if m.isfile()}
            prefix = 'igata-add-0.1.0/'
            for name, source in [('igata.lock', changed / 'igata.lock'),
                                 ('api.json', changed / 'api.json'),
                                 ('tests/recipe_0.rs', changed / 'smoke.rs')]:
                member = archive.extractfile(files[prefix + name])
                require(member is not None and member.read() == source.read_bytes(),
                        'packaged reviewed input differs')
            members = sorted(files)
        require({name: sha(original / name) for name in INPUTS} == original_hashes,
                'original project recipe changed')
        evidence.update(
            status='verified_local_reviewed_api_update', baseline_lock_sha256=sha(baseline/'igata.lock'),
            reviewed_inputs={name: sha(changed / name) for name in [*INPUTS, 'api.json']},
            reviewed_wasm_sha256=sha(changed / work / 'guest.wasm'),
            regenerated_crate=before, package_sha256=sha(package), package_members=members,
            actual_generated_test={'passed': 1, 'failed': 0, 'export_invocations': 3})
    finally:
        persist()
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
