#!/usr/bin/env python3
"""Exact derivative of the prior actual opt-s observer driver (test-only)."""
import ast,hashlib
OLD_SHA='7463a4c7ca60da78e72cfb22f19cbe73bb42bf2c1756b53cf597bd84b5bcd6f7'
def derive(old):
    if hashlib.sha256(old.encode()).hexdigest()!=OLD_SHA:raise ValueError('prior exact driver')
    def patch(a,b):
        nonlocal s
        if s.count(a)!=1:raise ValueError('derived driver anchor mismatch')
        s=s.replace(a,b,1)
    s=old
    patch('from observed_execute import final_observation\n','from observed_execute import final_observation\nimport instrument, localization_gate as localization, tiny_probe\n')
    patch("'scope':'one opt-s-only actual giant DuckDB constructor validation after measured representative margin; same source and official oracle, no production/default profile change'","'scope':'one opt-s-only actual giant DuckDB constructor test-site localization; exact original oracle with single-evaluation diagnostic wrappers; no production/default profile change'")
    patch("        env=m.actual_env();env['IGATA_BIN']=str(compiler);", "        system_oom=tiny_probe.global_oom()\n        env=m.actual_env();env['IGATA_BIN']=str(compiler);")
    patch("            result=m.guarded(cmd,source,runenv if runenv is not None else env,logs,name,watch,budget=budget,cap=cap);e['stages'][name]=result;put(logs/'progress.json',e);m.accepted(result,name);return result","            require(tiny_probe.global_oom()==system_oom,'system OOM counter changed before child')\n            result=m.guarded(cmd,source,runenv if runenv is not None else env,logs,name,watch,budget=budget,cap=cap);e['stages'][name]=result;put(logs/'progress.json',e);m.accepted(result,name);require(tiny_probe.global_oom()==system_oom,'system OOM counter changed after child');return result")
    patch("            result=None;oracle_verified=False\n            try:", """            result=None;oracle_verified=False;marker=None
            exec_env=buildenv
            if label=='official':
                marker=diag/'private-stage-marker.jsonl'
                with marker.open('xb'):pass
                exec_env={**buildenv,'IGATA_DUCKDB_STAGE_FILE':str(marker)}
            try:""")
    patch("                result=m.guarded(cmd,source,buildenv,logs,label+'-execute',target,budget=600,cap=cap)", "                require(tiny_probe.global_oom()==system_oom,'system OOM before actual execute')\n                result=m.guarded(cmd,source,exec_env,logs,label+'-execute',target,budget=600,cap=cap)")
    patch("                put(logs/'progress.json',e)\n            require(observation['accepted'],'exact execution observation unaccepted')", """                put(logs/'progress.json',e)
                if label=='official':
                    try:
                        require(marker is not None and marker.is_file() and not marker.is_symlink() and marker.stat().st_size<=8192,'private marker bound')
                        loc=localization.official(marker.read_bytes(),observation,e['expected_site_counts'])
                    except (ValueError,RuntimeError,OSError,UnicodeError,TypeError,KeyError):
                        loc={'status':'official_marker_invalid_or_missing','original_oracle_accepted':observation.get('accepted') is True,'marker_sha256':digest(marker) if marker is not None and marker.is_file() and not marker.is_symlink() and marker.stat().st_size<=8192 else None}
                    e['official_localization']=loc
                    d=loc.get('diagnostic',{});compact_localization={'status':loc['status'],'original_oracle_accepted':loc['original_oracle_accepted'],'marker_status':d.get('marker_status'),'marker_sha256':d.get('marker_sha256',loc.get('marker_sha256')),'last_phase':d.get('last_phase'),'site_counts':d.get('site_counts'),'failure':d.get('failure')}
                    print('IGATA_DUCKDB_GIANT_DIAG_OFFICIAL '+json.dumps(compact_localization,separators=(',',':')),flush=True)
                    put(logs/'progress.json',e)
            require(observation['accepted'],'exact execution observation unaccepted')
            require(tiny_probe.global_oom()==system_oom,'system OOM after actual execute')
            if label=='official':require(e['official_localization']['status']=='original_oracle_pass_and_complete_markers','instrumented marker parity unaccepted')""")
    patch("        official=work/'official';stage('official-generate'", """        e['same_helper_tiny']=tiny_probe.run(m,source,work/'marker-tiny',compiler,env,buildenv,e,profile_gate,metadata_graph,MOLD)
        require(e['same_helper_tiny']['status']=='actual_same_helper_tiny_parity_pass','same helper tiny hard gate')
        print('IGATA_DUCKDB_GIANT_DIAG_TINY_COMPLETE '+json.dumps({k:e['same_helper_tiny'][k] for k in ('status','original_tiny_exact_cases','staged_positive','intended_mutants','binary_sha256','source_sha256')},separators=(',',':')),flush=True)
        put(logs/'progress.json',e)
        official=work/'official';stage('official-generate'""")
    patch("        ids,files=lock_and_graph('official',official,256);actual('official',official,ids,files,TEST,CASE,7,GIANT_BUDGET,GIANT_CAP)", """        test=guest/'tests/duckdb-constructors.rs'
        require(not test.is_symlink() and test.read_bytes()==(source/'scripts/workloads/duckdb-constructors.rs').read_bytes(),'original prepared official oracle bytes')
        instrumented,sites=instrument.render(test.read_bytes())
        require(instrument.sha(instrumented)=='cd98505d3981acd8958d632ce250fed53123035c43c4224f491a0dd9c2cb6604' and sites=={str(k):v for k,v in localization.SITES.items()},'exact stage diagnostic transformation')
        e['expected_site_counts']=localization.expected_giant_counts(guest/'tests')
        e['official_instrumentation']={'original_test_sha256':digest(test),'instrumented_test_sha256':instrument.sha(instrumented),'site_lines':sites,'erasure_exact':True}
        test.write_bytes(instrumented)
        ids,files=lock_and_graph('official',official,256);actual('official',official,ids,files,TEST,CASE,7,GIANT_BUDGET,GIANT_CAP)""")
    # The original private full build/raw logs remain runner-local. Publish only
    # explicitly selected immutable identities, guarded facts and marker structure.
    start=s.index("    except Exception as exc:\n        e['status']='unaccepted';")
    end=s.index("    return int(e['status']!='actual_opt_s_giant_constructors_passed')",start)
    s=s[:start]+'''    except Exception as exc:
        e['status']='unaccepted';e['failure_category']=type(exc).__name__
    finally:
        receipt=logs/'final-receipt.json';put(receipt,e)
        public=work/'public';public.mkdir()
        safe={'status':e['status'],'scope':'one test-only official constructor localization, no production change','source_revision':e.get('source_revision'),'profile':PROFILE,'giant_build_budget_s':GIANT_BUDGET,'giant_target_cap_bytes':GIANT_CAP,'private_full_receipt_sha256':digest(receipt),'candidate_adopted':False}
        for key in ('compiler_sha256','archive_sha256','official_wasm_sha256','official_fixture_hashes','official_instrumentation','expected_site_counts','repo_input_hashes','representative','tiny_preexecute','official_preexecute','tiny_execution_observation','official_execution_observation','same_helper_tiny','official_localization'):
            if key in e:safe[key]=e[key]
        safe['stages']={n:{k:r[k] for k in ('status','exit','elapsed_s','max_child_rss_kib','disk_free_before','disk_free_after','watched_bytes_final') if k in r} for n,r in e['stages'].items()}
        kind=e.get('failure_category');safe['failure_category']=kind if kind in ('ValueError','RuntimeError','AssertionError','OSError','FileNotFoundError','JSONDecodeError') else 'other' if kind else None
        # Structural source/fixture names, known metadata, numerical stage
        # records, content digests; no raw log or raw binary.
        data=json.dumps(safe,sort_keys=True,indent=2)+'\\n'
        require(len(data.encode())<=256*1024,'public structured receipt bound')
        require(not re.search(r'(?i)(?:file://|(?<![A-Za-z0-9_./])/[A-Za-z_.~-][^\\\\s]*|[A-Z]:[\\\\\\\\/])',data),'unexpected absolute path in public receipt')
        (public/'receipt.json').write_text(data)
        compact={'status':safe['status'],'source_revision':safe['source_revision'],'compiler_sha256':safe.get('compiler_sha256'),'official_wasm_sha256':safe.get('official_wasm_sha256'),'original_tiny_accepted':safe.get('tiny_execution_observation',{}).get('accepted'),'same_helper_tiny_status':safe.get('same_helper_tiny',{}).get('status'),'official_oracle_accepted':safe.get('official_execution_observation',{}).get('accepted'),'official_localization_status':safe.get('official_localization',{}).get('status'),'failure_category':safe['failure_category'],'receipt_sha256':digest(public/'receipt.json')}
        print('IGATA_DUCKDB_GIANT_DIAG_COMPLETE '+json.dumps(compact,separators=(',',':')),flush=True)
''' +s[end:]
    a=ast.parse(old);b=ast.parse(s)
    defs=lambda tree:{n.name:ast.dump(n,include_attributes=False) for n in tree.body if isinstance(n,ast.FunctionDef) and n.name!='main'}
    if defs(a)!=defs(b):raise ValueError('non-main functions changed')
    return s
