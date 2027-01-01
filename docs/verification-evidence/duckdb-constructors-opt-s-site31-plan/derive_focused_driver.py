#!/usr/bin/env python3
"""Exact source-only narrow driver integration. No execution."""
import hashlib
OLD_SHA='1527bcd223b02094adf82a9b2251b6c4d619b33dc01c65ed2d4b886dc57e05ae'
NEW_SHA='766045c81aea4b40373e0b5a76f5279fe13210a7d535cc28c61337ee6257573b'
EDITS=[
  [
    "import argparse,hashlib,importlib.util,json,os,pathlib,re,shutil,subprocess,sys",
    "import argparse,base64,hashlib,importlib.util,json,math,os,pathlib,re,shutil,subprocess,sys,time"
  ],
  [
    "from observed_execute import final_observation\nimport instrument, localization_gate as localization, tiny_probe",
    "from observed_execute import final_observation\nLOCALIZED_DIR=ROOT/'docs/verification-evidence/duckdb-constructors-opt-s-localized-plan'\nsys.path.insert(0,str(LOCALIZED_DIR))\nimport instrument, localization_gate as localization, tiny_probe\nimport site31_overlay, site31_return_gate, companion_probe"
  ],
  [
    "GIANT_CAP=16*1024**3\nPROFILE",
    "GIANT_CAP=16*1024**3\nWHOLE_INTERNAL_BUDGET=149*60\nGIANT_EXECUTE_BUDGET=600\nREPORT_RESERVE=180\nARCHIVE_SHA512='IewXTNYEjsZCPE9weUWgtjGxUlMRo7qhX0GF6tq/KjK8bnY+RAl4cyUdYUfcdzbyb4b9ZxPC+FOsCcxgaKFWMg=='\nPRIOR_WASM_SHA256='45d72a81fba8e57693d890da837c7041310e385e75619a8559839b15388dfe97'\nPROFILE"
  ],
  [
    "for key in ('source-root','igata-bin','archive','work'):p.add_argument('--'+key,type=pathlib.Path,required=True)",
    "for key in ('source-root','igata-bin','archive','work','clock-file'):p.add_argument('--'+key,type=pathlib.Path,required=True)"
  ],
  [
    "    try:\n        e['representative']=prelim();",
    "    try:\n        clock=a.clock_file.resolve(strict=True);temp=pathlib.Path(os.environ['RUNNER_TEMP']).resolve(strict=True)\n        require(clock==temp/'duckdb-site31-giant-clock.json' and clock.is_file() and not a.clock_file.is_symlink() and clock.stat().st_size<=256,'clock_file_identity')\n        start=json.loads(clock.read_text())\n        require(type(start) is dict and set(start)=={'schema','monotonic_start'} and start['schema']==1 and type(start['monotonic_start']) in (int,float) and math.isfinite(start['monotonic_start']),'clock_schema')\n        def remaining():\n            elapsed=time.monotonic()-start['monotonic_start'];require(elapsed>=0,'clock_monotonic')\n            return WHOLE_INTERNAL_BUDGET-elapsed\n        require(remaining()>0,'whole_deadline')\n        with archive.open('rb') as f:archive_sha512=base64.b64encode(hashlib.file_digest(f,'sha512').digest()).decode('ascii')\n        require(archive_sha512==ARCHIVE_SHA512,'exact_pinned_archive')\n        e['archive_sha512']=archive_sha512\n        e['representative']=prelim();"
  ],
  [
    "        def stage(name,cmd,watch,budget,cap,runenv=None):\n            require(tiny_probe.global_oom()==system_oom,'system OOM counter changed before child')",
    "        def stage(name,cmd,watch,budget,cap,runenv=None):\n            reserve=GIANT_EXECUTE_BUDGET+REPORT_RESERVE if name=='official-build' else REPORT_RESERVE\n            avail=remaining()\n            require(avail>=budget+reserve,'remaining_budget_refused')\n            if name=='official-build':\n                e['official_build_budget_gate']={'remaining_seconds_floor':int(avail),'required_seconds':budget+reserve,'build_budget_seconds':budget,'execute_reserve_seconds':GIANT_EXECUTE_BUDGET,'report_reserve_seconds':REPORT_RESERVE}\n                print('IGATA_DUCKDB_GIANT_SITE31_BUDGET '+json.dumps(e['official_build_budget_gate'],separators=(',',':')),flush=True)\n                put(logs/'progress.json',e)\n            require(tiny_probe.global_oom()==system_oom,'system OOM counter changed before child')"
  ],
  [
    "            result=None;oracle_verified=False;marker=None",
    "            result=None;oracle_verified=False;marker=None;return_marker=None"
  ],
  [
    "                with marker.open('xb'):pass\n                exec_env={**buildenv,'IGATA_DUCKDB_STAGE_FILE':str(marker)}",
    "                with marker.open('xb'):pass\n                return_marker=diag/'private-site31-return-marker.jsonl'\n                with return_marker.open('xb'):pass\n                exec_env={**buildenv,'IGATA_DUCKDB_STAGE_FILE':str(marker),'IGATA_DUCKDB_SITE31_FILE':str(return_marker)}"
  ],
  [
    "                require(tiny_probe.global_oom()==system_oom,'system OOM before actual execute')\n                result=m.guarded(cmd,source,exec_env,logs,label+'-execute',target,budget=600,cap=cap)",
    "                require(remaining()>=GIANT_EXECUTE_BUDGET+REPORT_RESERVE,'remaining_execute_budget_refused')\n                require(tiny_probe.global_oom()==system_oom,'system OOM before actual execute')\n                result=m.guarded(cmd,source,exec_env,logs,label+'-execute',target,budget=GIANT_EXECUTE_BUDGET,cap=cap)"
  ],
  [
    "                    print('IGATA_DUCKDB_GIANT_DIAG_OFFICIAL '+json.dumps(compact_localization,separators=(',',':')),flush=True)\n                    put(logs/'progress.json',e)",
    "                    print('IGATA_DUCKDB_GIANT_DIAG_OFFICIAL '+json.dumps(compact_localization,separators=(',',':')),flush=True)\n                    ret=site31_return_gate.observe(return_marker,loc,observation,e['official_preexecute'])\n                    e['official_result_return']=ret\n                    print('IGATA_DUCKDB_GIANT_SITE31_RETURN '+json.dumps(ret,separators=(',',':')),flush=True)\n                    put(logs/'progress.json',e)"
  ],
  [
    "            if label=='official':require(e['official_localization']['status']=='original_oracle_pass_and_complete_markers','instrumented marker parity unaccepted')",
    "            if label=='official':\n                require(e['official_localization']['status']=='original_oracle_pass_and_complete_markers','instrumented marker parity unaccepted')\n                require(e['official_result_return']['status']=='site31_returned_ok_empty' and e['official_result_return']['boundary_return_observed'] is True,'site31_success_marker_parity')"
  ],
  [
    "        official=work/'official';stage('official-generate'",
    "        require(remaining()>REPORT_RESERVE,'remaining_tiny_budget_refused')\n        e['site31_companion_tiny']=companion_probe.run(m,source,work/'site31-companion',compiler,env,buildenv,e,metadata_graph,profile_gate,MOLD,system_oom,remaining)\n        require(e['site31_companion_tiny']['status']=='actual_site31_same_helper_tiny_pass','site31_companion_hard_gate')\n        print('IGATA_DUCKDB_GIANT_SITE31_TINY_COMPLETE '+json.dumps({k:e['site31_companion_tiny'][k] for k in ('status','actual_cases','ordinary_positive','intended_false_empty_result_controls','compiler_sha256','binary_sha256','helper_sha256','generated_sha256')},separators=(',',':')),flush=True)\n        put(logs/'progress.json',e)\n        official=work/'official';stage('official-generate'"
  ],
  [
    "        e['official_wasm_sha256']=digest(official/'duckdb-mvp.wasm');guest=official/'guest';",
    "        e['official_wasm_sha256']=digest(official/'duckdb-mvp.wasm');require(e['official_wasm_sha256']==PRIOR_WASM_SHA256,'same_pinned_official_wasm');guest=official/'guest';"
  ],
  [
    "        instrumented,sites=instrument.render(test.read_bytes())\n        require(instrument.sha(instrumented)=='cd98505d3981acd8958d632ce250fed53123035c43c4224f491a0dd9c2cb6604' and sites=={str(k):v for k,v in localization.SITES.items()},'exact stage diagnostic transformation')",
    "        instrumented,sites,overlay_identity=site31_overlay.render(test.read_bytes())\n        require(instrument.sha(instrumented)==site31_overlay.NEW and sites=={str(k):v for k,v in localization.SITES.items()},'exact stage and return diagnostic transformation')"
  ],
  [
    "        e['official_instrumentation']={'original_test_sha256':digest(test),'instrumented_test_sha256':instrument.sha(instrumented),'site_lines':sites,'erasure_exact':True}",
    "        e['official_instrumentation']={'original_test_sha256':digest(test),'instrumented_test_sha256':instrument.sha(instrumented),'site_lines':sites,'erasure_exact':True,**overlay_identity}"
  ],
  [
    "'official_execution_observation','same_helper_tiny','official_localization')",
    "'official_execution_observation','same_helper_tiny','official_localization','archive_sha512','site31_companion_tiny','official_result_return','official_build_budget_gate')"
  ],
  [
    "'official_localization_status':safe.get('official_localization',{}).get('status'),'failure_category'",
    "'official_localization_status':safe.get('official_localization',{}).get('status'),'site31_companion_status':safe.get('site31_companion_tiny',{}).get('status'),'site31_return_status':safe.get('official_result_return',{}).get('status'),'focused_failure_discriminant_observed':safe.get('official_result_return',{}).get('focused_failure_discriminant_observed',False),'failure_category'"
  ],
  [
    "import site31_overlay, site31_return_gate, companion_probe",
    "import site31_overlay, site31_return_gate, companion_probe, site31_budget"
  ],
  [
    "        def remaining():\n            elapsed=time.monotonic()-start['monotonic_start'];require(elapsed>=0,'clock_monotonic')\n            return WHOLE_INTERNAL_BUDGET-elapsed",
    "        require((WHOLE_INTERNAL_BUDGET,GIANT_BUDGET,GIANT_EXECUTE_BUDGET,REPORT_RESERVE)==(site31_budget.WHOLE_INTERNAL,site31_budget.GIANT_BUILD,site31_budget.GIANT_EXECUTE,site31_budget.REPORT),'exact_budget_module')\n        def remaining():return site31_budget.remaining(start['monotonic_start'],time.monotonic())"
  ],
  [
    "            reserve=GIANT_EXECUTE_BUDGET+REPORT_RESERVE if name=='official-build' else REPORT_RESERVE\n            avail=remaining()\n            require(avail>=budget+reserve,'remaining_budget_refused')\n            if name=='official-build':\n                e['official_build_budget_gate']={'remaining_seconds_floor':int(avail),'required_seconds':budget+reserve,'build_budget_seconds':budget,'execute_reserve_seconds':GIANT_EXECUTE_BUDGET,'report_reserve_seconds':REPORT_RESERVE}",
    "            reservation=site31_budget.admit(remaining(),name,budget)\n            if name=='official-build':\n                e['official_build_budget_gate']=reservation"
  ],
  [
    "                require(remaining()>=GIANT_EXECUTE_BUDGET+REPORT_RESERVE,'remaining_execute_budget_refused')",
    "                site31_budget.execute_admit(remaining())"
  ],
  [
    "    except Exception as exc:\n        e['status']='unaccepted';e['failure_category']=type(exc).__name__",
    "    except Exception as exc:\n        e['status']='unaccepted';e['failure_category']=type(exc).__name__\n        fixed={'clock_file_identity','clock_schema','clock_monotonic','exact_budget_module','budget_shape','unchanged_giant_build_cap','remaining_budget_refused','remaining_execute_budget_refused','remaining_tiny_budget_refused','remaining_companion_budget_refused','whole_deadline','exact_pinned_archive','same_pinned_official_wasm','site31_companion_hard_gate','site31_success_marker_parity'}\n        e['failure_code']=exc.args[0] if type(exc) in (ValueError,RuntimeError) and len(exc.args)==1 and type(exc.args[0]) is str and exc.args[0] in fixed else None"
  ],
  [
    "        kind=e.get('failure_category');safe['failure_category']",
    "        safe['failure_code']=e.get('failure_code')\n        kind=e.get('failure_category');safe['failure_category']"
  ],
  [
    "'failure_category':safe['failure_category'],'receipt_sha256'",
    "'failure_category':safe['failure_category'],'failure_code':safe['failure_code'],'receipt_sha256'"
  ],
  [
    "        require(remaining()>0,'whole_deadline')\n        with archive.open",
    "        require(remaining()>0,'whole_deadline')\n        site31_budget.admit(remaining(),'official-build',GIANT_BUDGET)  # impossible after setup: stop before compiler\n        with archive.open"
  ],
  [
    "        put(logs/'progress.json',e)\n        official=work/'official';stage('official-generate'",
    "        put(logs/'progress.json',e)\n        site31_budget.admit(remaining(),'official-build',GIANT_BUDGET)  # impossible after tiny: stop before official generation\n        official=work/'official';stage('official-generate'"
  ]
]
def sha(b):return hashlib.sha256(b).hexdigest()
def derive(old):
    if sha(old.encode())!=OLD_SHA:raise ValueError('old_driver_digest')
    text=old
    for a,b in EDITS:
        if text.count(a)!=1:raise ValueError('driver_edit_anchor')
        text=text.replace(a,b,1)
    if sha(text.encode())!=NEW_SHA:raise ValueError('new_driver_digest')
    back=text
    for a,b in reversed(EDITS):
        if back.count(b)!=1:raise ValueError('driver_inverse_anchor')
        back=back.replace(b,a,1)
    if back!=old:raise ValueError('driver_inverse')
    return text
