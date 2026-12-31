#!/usr/bin/env python3
"""Small actual generated binding/C-C++ fixture validation; never publish or mutate repository recipes."""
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


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run(command, path, cwd, env):
    with path.open('wb') as stream:
        result = subprocess.run(command, cwd=cwd, env=env, stdout=stream,
                                stderr=subprocess.STDOUT, timeout=600)
    # Log digest and actual exit distinguish compiler failures from runtime tests.
    text = path.read_text(errors='replace')
    print('\n'.join(text.splitlines()[-45:]), flush=True)
    return result.returncode, sha(path), text


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--case', choices=('recipe', 'capi'), required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--compiler', type=Path, required=True)
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    compiler = args.compiler.resolve(strict=True)
    env = dict(os.environ, CARGO_NET_OFFLINE='true', CARGO_INCREMENTAL='0',
               CARGO_PROFILE_DEV_DEBUG='0', CARGO_BUILD_JOBS='2')
    # Root Cargo test must reuse the normal locked compiler build, not a
    # separate recipe target. Individual generated C API tests set their own.
    env.pop('CARGO_TARGET_DIR', None)
    env.pop('CARGO_BUILD_TARGET_DIR', None)
    receipt = {'status': 'unverified', 'case': args.case,
               'revision': subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip(),
               'compiler_sha256': sha(compiler), 'stages': {}}
    try:
        if args.case == 'capi':
            command = ['cargo','test','--locked','--offline','-j1','--test','c_api',
                       'guest_memory_exports_link_across_instances_and_charge_each_alias','--','--exact','--nocapture']
            rc, digest, log = run(command, out/'test.log', ROOT, env)
            receipt['stages']['actual_capi'] = {'exit':rc,'log_sha256':digest,'args':command}
            require(rc == 0 and
                    'test guest_memory_exports_link_across_instances_and_charge_each_alias ... ok' in log and
                    re.search(r'(?m)^test result: ok\. 1 passed; 0 failed; 0 ignored;',log),
                    'C/C++ standalone generated ABI test did not pass')
            receipt.update(status='verified_actual_capi_memory_links',
                           actual_c_and_cpp_link_and_run=True,
                           scope='selected actual C11/C++17 generated archive memory-import alias/identity/growth/quota fixture')
        else:
            source = ROOT/'recipes/abi'
            fixture = out/'fixture'
            fixture.mkdir()
            files = ('abi.c','abi.h','smoke.rs','igata.toml')
            for name in files:
                shutil.copyfile(source/name,fixture/name)
            receipt['source_sha256'] = {name:sha(fixture/name) for name in files}
            lock = fixture/'igata.lock'
            receipt['lock_origin'] = 'committed' if (source/'igata.lock').is_file() else 'generated_for_this_run'
            if receipt['lock_origin'] == 'committed':
                shutil.copyfile(source/'igata.lock',lock)
            env['CARGO_TARGET_DIR'] = str(out/'cargo-target')
            for stage in ('build','test','package'):
                stage_args = [stage,'igata.toml']
                if stage != 'build' or receipt['lock_origin'] == 'committed':
                    stage_args += ['--locked']
                rc, digest, log = run([str(compiler),*stage_args],out/(stage+'.log'),fixture,env)
                receipt['stages'][stage] = {'exit':rc,'log_sha256':digest,'args':stage_args}
                require(rc == 0, stage+' failed')
                if stage == 'build':
                    require(lock.is_file(),'build omitted lock')
                    first_lock = lock.read_bytes()
                    (out/'igata.lock').write_bytes(first_lock)
                require(lock.read_bytes() == first_lock, 'locked command changed lock')
                if stage == 'test':
                    for name in ('typed_layout_strings_and_explicit_ownership',
                                 'explicit_function_table_callbacks_are_not_memory_offsets'):
                        require(f'test {name} ... ok' in log,'missing actual generated test: '+name)
                    require(re.search(r'(?m)^test result: ok\. 2 passed; 0 failed; 0 ignored;',log),
                            'generated ABI tests did not pass')
            generated=fixture/'target/igata/igata-abi'
            package=out/'cargo-target/package/igata-abi-0.1.0.crate'
            with tarfile.open(package,'r:gz') as archive:
                members={m.name.removeprefix('igata-abi-0.1.0/'):m for m in archive.getmembers() if m.isfile()}
                for name,path in {'igata.lock':lock,'api.json':generated/'api.json','tests/recipe_0.rs':fixture/'smoke.rs'}.items():
                    member=archive.extractfile(members[name])
                    require(member is not None and member.read()==path.read_bytes(),'package member differs: '+name)
                require('src/bindings.rs' in members and 'bom.cdx.json' in members,'missing bindings or SBOM')
            api=json.loads((generated/'api.json').read_text())
            record = api.get('RecordDecl:Pair', {})
            require(record.get('kind') == 'RecordDecl' and
                    [(x.get('name'), x.get('type')) for x in record.get('members', [])
                     if x.get('kind') == 'FieldDecl'] ==
                    [('left','unsigned int'),('tag','unsigned char'),('right','unsigned int')],
                    'missing exact aggregate metadata members')
            callback = api.get('FunctionDecl:call_callback', {})
            require(callback.get('callable') is True
                    and callback.get('parameters') == ['int (*)(int)', 'int'],
                    'missing exact callback declaration metadata')
            require(callback.get('parameter_binding_types') == ['GuestFnI32ToI32', 'i32'],
                    'missing typed callback parameter ABI')
            for name, kind in [('maybe_callback', 'GuestFnI32ToI32'),
                               ('direct_callback', 'GuestFnI32ToI32'),
                               ('zero_callback', 'GuestFnI32')]:
                require(api.get('FunctionDecl:'+name, {}).get('return_binding_type') == kind,
                        'missing exact typed callback result: '+name)
            require(api['FunctionDecl:call_alias']['parameter_binding_types'] ==
                    ['GuestFnI32ToI32', 'i32'], 'typedef callback ABI differs')
            require(api['FunctionDecl:sum_array']['callable'] is True,
                    'array data pointer became unsupported')
            bindings=(generated/'crate/src/bindings.rs').read_text()
            require(re.search(r'pub fn call_sum_array<[^>]+>\(vm: &mut Instance<H>, p0: GuestPtr\)',bindings),
                    'array data pointer became a function slot')
            for name in ('unsupported_callback','unsupported_qualified','unsupported_complex'):
                require(api['FunctionDecl:'+name]['callable'] is False
                        and 'pub fn call_'+name not in bindings,
                        'unsupported callback became callable: '+name)
            negative=out/'negative'
            (negative/'src').mkdir(parents=True)
            (negative/'Cargo.toml').write_text(
                '[package]\nname="typed-slot-negative"\nversion="0.1.0"\nedition="2024"\n'
                '[dependencies]\nigata-abi={path="../fixture/target/igata/igata-abi/crate"}\n')
            compile_errors={
                'data-as-slot': ('E0308','expected `GuestFnI32ToI32`, found `GuestPtr`'),
                'slot-as-data': ('E0599','no method named `bytes`'),
                'wrong-signature': ('E0308','expected `GuestFnI32ToI32`, found `GuestFnI32`'),
            }
            for case,(code,diagnostic) in compile_errors.items():
                rust_source=ROOT/'scripts/binding-abi-negative'/(case+'.rs')
                shutil.copyfile(rust_source,negative/'src/main.rs')
                command=['cargo','check','--offline']
                rc,digest,log=run(command,out/(case+'.log'),negative,env)
                receipt['stages'][case]={'exit':rc,'log_sha256':digest,'source_sha256':sha(rust_source)}
                require(rc==101 and re.findall(r'(?m)^error\[(E\d+)\]',log)==[code]
                        and diagnostic in log,'wrong compile-fail result: '+case)
            require(sha(source/'igata.toml')==receipt['source_sha256']['igata.toml'] and
                    all(sha(source/name)==receipt['source_sha256'][name] for name in files),
                    'project source altered')
            receipt.update(status='verified_actual_generated_binding_fixture',
                           actual_test={'passed':2,'failed':0},
                           lock_sha256=sha(lock),lock_content=first_lock.decode(),
                           wasm_sha256=sha(generated/'guest.wasm'),api_sha256=sha(generated/'api.json'),
                           package_sha256=sha(package),package_members=sorted(members),
                           scope='small generated C ABI wrappers with explicit aggregate shim, nullable data and function pointers, bytes/strings/RAII, typed i32 and i32-to-i32 function-table slots, array data pointer, three exact compile-fail controls; general signatures/aggregate values/native C++ ABI not claimed')
    except (RuntimeError, KeyError, OSError, ValueError, subprocess.SubprocessError) as error:
        # Keep the detailed log separately; compact receipt is safe to inspect.
        receipt['failure_category']=type(error).__name__
        if isinstance(error, RuntimeError):
            receipt['reason']=str(error)
    finally:
        (out/'receipt.json').write_text(json.dumps(receipt,indent=2)+'\n')
        print('IGATA_BINDING_ABI_RECEIPT '+json.dumps(receipt,separators=(',',':')),flush=True)
    return int(receipt['status']=='unverified')


if __name__ == '__main__':
    raise SystemExit(main())
