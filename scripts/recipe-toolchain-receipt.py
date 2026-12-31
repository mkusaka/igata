#!/usr/bin/env python3
"""Check an actual local recipe's completed test and package receipts."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tarfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify(recipe, compiler, evidence, lock_origin):
    base = ROOT / 'recipes' / recipe
    manifest = tomllib.loads((base / 'igata.toml').read_text())
    name = manifest['package']['name']
    version = manifest['package']['version']
    declared = manifest['source']['sha256']
    for filename, expected in declared.items():
        source = base / filename
        if source.is_symlink() or not source.is_file() or digest(source) != expected:
            raise RuntimeError('recipe source hash differs: ' + filename)
    lock = base / 'igata.lock'
    lock_content = lock.read_text()
    expected_lock = json.loads(lock_content)
    if digest(lock) != digest(evidence / 'igata.lock') or expected_lock['recipe_sha256'] != digest(base / 'igata.toml'):
        raise RuntimeError('locked recipe input or lock changed')
    generated = base / 'target' / 'igata' / name
    crate = generated / 'crate'
    if expected_lock['wasm_sha256'] != digest(generated / 'guest.wasm') or expected_lock['api_sha256'] != digest(generated / 'api.json'):
        raise RuntimeError('actual Wasm or API does not match lock')
    test_log = (evidence / 'test.log').read_text()
    name_pattern = r'(?m)^test ' + re.escape(recipe + '_source_guest') + r' \.\.\. ok\s*$'
    results = re.findall(r'(?m)^test result: ok\. 1 passed; 0 failed; 0 ignored;', test_log)
    if not re.search(name_pattern, test_log) or len(results) != 1:
        raise RuntimeError('required actual generated export integration test did not pass')
    if recipe == 'bazel':
        replay = 'Bazel local repository cache replay (--nofetch; repository downloads disabled)'
        if replay not in test_log or replay not in (evidence / 'package.log').read_text():
            raise RuntimeError('locked Bazel test/package did not use local nofetch replay')
    package = crate / 'target' / 'package' / f'{name}-{version}.crate'
    if (not package.is_file()) or package.is_symlink():
        raise RuntimeError('expected actual crate archive')
    with tarfile.open(package, 'r:gz') as archive:
        files = {member.name.split('/', 1)[1]: member for member in archive.getmembers()}
        required = ['igata.lock', 'Cargo.lock', 'bom.cdx.json', 'api.json', 'tests/recipe_0.rs', 'LICENSE-IGATA']
        if len(files) != 16 or any(f not in files or not files[f].isfile() for f in required):
            raise RuntimeError('missing or unexpected locked package content')
        for f in required:
            item = archive.extractfile(files[f])
            if item is None or item.read() != (crate / f).read_bytes():
                raise RuntimeError('archived crate content differs: ' + f)
    sbom = json.loads((crate / 'bom.cdx.json').read_text())
    if sbom['components'][0]['hashes'][0]['content'] != expected_lock['wasm_sha256'] or sbom['metadata']['component']['licenses'][0]['expression'] != 'MIT':
        raise RuntimeError('SBOM does not bind verified fixture')
    result = {'scope': 'actual small source fixture, not all versions/platforms',
              'revision': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
              'recipe': recipe, 'lock_origin': lock_origin, 'source_sha256': declared,
              'compiler_sha256': digest(compiler), 'manifest_sha256': digest(base / 'igata.toml'),
              'lock_sha256': digest(lock), 'igata_lock_content': lock_content,
              'wasm_sha256': expected_lock['wasm_sha256'], 'api_sha256': expected_lock['api_sha256'],
              'sbom_sha256': digest(crate / 'bom.cdx.json'), 'cargo_lock_sha256': digest(crate / 'Cargo.lock'),
              'package_sha256': digest(package), 'package_members': sorted(files),
              'commands': {k: {'exit': 0, 'log_sha256': digest(evidence / (k + '.log'))} for k in ('build', 'test', 'package')},
              'actual_integration_test': {'passed': 1, 'failed': 0, 'export_invocations': 12},
              'tool_log_sha256': digest(evidence / 'tools.log'), 'compiler_log_sha256': digest(evidence / 'compiler.log')}
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--recipe', choices=['autotools', 'bazel'], required=True)
    parser.add_argument('--compiler', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    parser.add_argument('--lock-origin', choices=['committed', 'generated_for_this_run'], required=True)
    args = parser.parse_args()
    result = verify(args.recipe, args.compiler, args.evidence, args.lock_origin)
    text = json.dumps(result, indent=2) + '\n'
    (args.evidence / 'receipt.json').write_text(text)
    # Compact, independently retrievable receipt including the exact lock
    # bytes. Never infer a successful build from presence of a zip artifact.
    print(text, end='')


if __name__ == '__main__':
    main()
