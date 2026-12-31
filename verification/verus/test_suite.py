#!/usr/bin/env python3
"""Synthetic result-parser controls; no solver/ordinary success implied."""
import sys
import unittest
from unittest.mock import patch
import copy
import json
import tempfile
from pathlib import Path
sys.dont_write_bytecode = True
import run_suite
from run_suite import MIN_SOURCE_OBLIGATIONS, VERIFICATION, checked_summary, matching_temporal_receipt

SOURCE = VERIFICATION / 'wasm_semantics_negative.rs'
TEXT = SOURCE.read_text()
LINE = next(i for i, line in enumerate(TEXT.splitlines(), start=1) if 'ensures wasm_chain' in line)


def positive(verified=MIN_SOURCE_OBLIGATIONS):
    return f'verification results:: {verified} verified, 0 errors\n'


def negative(path=SOURCE, line=LINE, category='postcondition not satisfied', count=1):
    return (f'error: {category}\n --> {path}:{line}:13\n  |\n  | failed this postcondition\n'
            f'\nverification results:: {MIN_SOURCE_OBLIGATIONS} verified, {count} errors\n'
            'error: aborting due to 1 previous error\n')


class Checks(unittest.TestCase):

    def test_hosted_pure_math_exact_source_count_and_spans(self):
        for path,(digest,count,negative_mode,nerrors) in run_suite.HOSTED_PURE_MATH_EXACT.items():
            source=path.read_text()
            self.assertEqual(run_suite.sha(source.encode()),digest)
            summary=f'verification results:: {count} verified, {nerrors} errors\n'
            if negative_mode:
                names=run_suite.ABSTRACT_NEGATIVE_RECORDS[path][1]
                self.assertEqual(len(names),nerrors)
                blocks=[f'error: postcondition not satisfied\n --> {path}:{line}:{col}\n  | failed this postcondition\n' for name,line,col in names]
                log='\n'.join(blocks)+summary+f'error: aborting due to {nerrors} previous errors\n'
                self.assertEqual(checked_summary(1,log,path,source,True,count)['errors'],nerrors)
                for bad in (log.replace(':13\n',':14\n',1),log.replace('postcondition not satisfied','assertion failed',1),log.replace('previous errors','previous error'),'\n'.join(blocks[:-1])+summary,log.replace(str(path),str(path.with_name('wrong.rs')),1)):
                    with self.assertRaises(ValueError):checked_summary(1,bad,path,source,True,count)
            else:
                log=summary
                self.assertEqual(checked_summary(0,log,path,source,False,count)['verified'],count)
            for bad in (log.replace(f'{count} verified',f'{count+1} verified'), 'note: unknown\n'+log, 'warning: unknown\n'+log, log+'rlimit\n'):
                with self.assertRaises(ValueError):checked_summary(1 if negative_mode else 0,bad,path,source,negative_mode,count)
            with self.assertRaises(ValueError):checked_summary(1 if negative_mode else 0,log,path,source+' ',negative_mode,count)

    def test_formal_workflow_tracks_verifier_inputs(self):
        # Model only the quoted path glob subset in this workflow, not a GitHub event replay.
        import fnmatch,re
        from functools import lru_cache
        yml=(VERIFICATION.parent/'.github/workflows/formal-verus.yml').read_text()
        def rules(event):
            block=re.search(r'^  '+event+r':\n((?:    [^\n]*\n)+)',yml,re.M)
            self.assertIsNotNone(block)
            paths=re.search(r'^    paths:\n((?:      - [^\n]*\n)+)',block[1],re.M)
            self.assertIsNotNone(paths)
            ans=[]
            for line in paths[1].splitlines():
                item=re.fullmatch(r"      - '(!?[A-Za-z0-9_./*-]+)'",line)
                self.assertIsNotNone(item)
                ans.append(item[1])
            self.assertEqual(len(ans),len(set(ans)))
            return ans
        def selected(globs,path):
            hit=False
            for rule in globs:
                chunks=tuple(rule.lstrip('!').split('/'));parts=tuple(path.split('/'))
                @lru_cache(None)
                def matches(i,j):
                    if i==len(chunks):return j==len(parts)
                    if chunks[i]=='**':
                        return matches(i+1,j) or (j<len(parts) and matches(i,j+1))
                    return j<len(parts) and fnmatch.fnmatchcase(parts[j],chunks[i]) and matches(i+1,j+1)
                if matches(0,0):hit=not rule.startswith('!')
            return hit
        expected={
            'verification/*.wasm.hex':'verification/typed_control_demo.wasm.hex',
            'verification/*.rs.in':'verification/typed_store_sidecar_memory.rs.in',
            'verification/w03_discriminant_actual.rs.txt':'verification/w03_discriminant_actual.rs.txt',
            'verification/*_evidence.json':'verification/wasm_store_windows_evidence.json',
            'verification/i32-extra-evidence.json':'verification/i32-extra-evidence.json',
            'verification/w03_discriminant_origin.json':'verification/w03_discriminant_origin.json',
            'verification/*-math/*.rs':'verification/greedy-batch-math/negative.rs',
            'verification/*-math/receipt.json':'verification/minload-math/receipt.json',
            'verification/spool-range/*.rs':'verification/spool-range/ordinal.rs',
            'verification/spool-range/receipt.json':'verification/spool-range/receipt.json',
            'tests/fixtures/contiguous.wat':'tests/fixtures/contiguous.wat',
            'tests/guests/preview2-env-children.wat':'tests/guests/preview2-env-children.wat',
        }
        no=('docs/formal-verification.md','verification/tla/wait_protocol.md',
            'verification/spool-range/README.md','verification/kani/unrelated.rs',
            'verification/loom/unrelated.rs','verification/memory_perf_rejected_candidate.json',
            'tests/guests/unrelated.wat')
        push=rules('push');self.assertEqual(push,rules('pull_request'))
        for rule,witness in expected.items():
            self.assertTrue((VERIFICATION.parent/witness).is_file(),witness)
            self.assertIn(rule,push)
            self.assertTrue(selected(push,witness),witness)
            self.assertFalse(selected([x for x in push if x!=rule],witness),rule)
        for path in no:self.assertFalse(selected(push,path),path)
        self.assertTrue(selected([x for x in push if x!='!verification/**/*.md'],no[1]))
        self.assertTrue(selected(push+['verification/**'],no[3]))
    def test_exact_emit_threshold_receipt(self):
        doc=json.loads((VERIFICATION/'optimizer_emit_threshold_initial_evidence.json').read_text())
        self.assertTrue(run_suite.check_optimizer_emit_threshold_receipt(doc))
        for case,key,value in [('wrong_threshold','intended_diagnostic_count',1),('wrong_increment','candidate_sha256','0'*64),('positive','other_errors',1)]:
            bad=copy.deepcopy(doc);bad['cases'][case][key]=value
            self.assertFalse(run_suite.check_optimizer_emit_threshold_receipt(bad))

    def test_named_division_and_source_free_sidecar_receipts(self):
        old=json.loads((VERIFICATION/'typed_division_initial_evidence.json').read_text())
        doc=old['actual']
        parent={k:doc[k] for k in ('compiler_sha256','source_export','source_artifacts','independent_semantics_sha256','verifier_version')}
        parent['status']='verified_named_typed_control_artifact'
        self.assertTrue(run_suite.check_typed_division_receipt(doc,parent,doc['reused_source_receipt_sha256']))
        bad=copy.deepcopy(doc);bad['functions'][6]['dispatcher_index']=6
        self.assertFalse(run_suite.check_typed_division_receipt(bad,parent,doc['reused_source_receipt_sha256']))
        self.assertFalse(run_suite.check_typed_division_receipt(doc,parent,'0'*64))
        side=json.loads((VERIFICATION/'typed_division_sidecar_evidence.json').read_text())
        self.assertTrue(run_suite.check_typed_division_sidecar_receipt(side,doc,old['actual_receipt_sha256']))
        for key,value in [('dispatcher_index',4),('ordinary_generated_hashes',{}),('proof_overlay_sha256','0'*64)]:
            bad=copy.deepcopy(side);bad['identity'][key]=value
            self.assertFalse(run_suite.check_typed_division_sidecar_receipt(bad,doc,old['actual_receipt_sha256']))
        bad=copy.deepcopy(side);bad['consumer']['results']['wrong_overflow']['diagnostics']=['assertion failed']
        self.assertFalse(run_suite.check_typed_division_sidecar_receipt(bad,doc,old['actual_receipt_sha256']))

    def test_bitcount_receipt_exact_source_and_negative_controls(self):
        doc=json.loads((VERIFICATION/'bitcount_initial_evidence.json').read_text())['proof']
        parent={k:doc[k] for k in ('compiler_sha256','source_export','source_artifacts','independent_semantics_sha256')}
        parent.update(status='verified_named_typed_control_artifact',
                      verifier_version='Version: '+run_suite.VERSION+'\nToolchain: 1.100.1-x86_64-unknown-linux-gnu')
        parent_sha=doc['reused_source_receipt_sha256']
        self.assertTrue(run_suite.check_bitcount_receipt(doc,parent,parent_sha))
        self.assertFalse(run_suite.check_bitcount_receipt(doc,parent,'0'*64))
        bad=copy.deepcopy(doc)
        bad['operators']['i32_clz']['results']['wrong_fuel']['errors']=2
        self.assertFalse(run_suite.check_bitcount_receipt(bad,parent,parent_sha))
        bad=copy.deepcopy(doc);bad['operators'].pop('i64_popcnt')
        self.assertFalse(run_suite.check_bitcount_receipt(bad,parent,parent_sha))

    def test_positive_requires_complete_summary(self):
        self.assertEqual(checked_summary(0, positive(), SOURCE, TEXT)['errors'], 0)
        for code, log in [(1, positive()), (None, positive()), (0, positive(MIN_SOURCE_OBLIGATIONS-1)),
                          (0, positive()+positive()), (0, 'timeout')]:
            with self.assertRaises(ValueError): checked_summary(code, log, SOURCE, TEXT)

    def test_exact_negative_location(self):
        got = checked_summary(1, negative(), SOURCE, TEXT, True)
        self.assertEqual(got['expected_rejections'], ['incorrect_add_one_lowering'])
        for code, log in [(0, negative()), (1, negative(SOURCE.with_name('wasm_semantics.rs'))),
                          (1, negative(line=1)), (1, negative(category='assertion failed')),
                          (1, negative(count=2)), (None, negative()),
                          (1, negative().replace('failed this postcondition', 'wrong failure'))]:
            with self.assertRaises(ValueError): checked_summary(code, log, SOURCE, TEXT, True)

    def test_all_expected_functions_must_reject(self):
        source = 'proof fn incorrect_a()\n    ensures false,\n{ }\nproof fn incorrect_b()\n    ensures false,\n{ }\n'
        log = f'error: postcondition not satisfied\n --> {SOURCE}:2:1\nfailed this postcondition\n'
        duplicated = log + log + f'verification results:: {MIN_SOURCE_OBLIGATIONS} verified, 2 errors\n'
        with self.assertRaises(ValueError): checked_summary(1, duplicated, SOURCE, source, True)
        distinct = log + log.replace(':2:1', ':5:1') + f'verification results:: {MIN_SOURCE_OBLIGATIONS} verified, 2 errors\n'
        self.assertEqual(checked_summary(1, distinct, SOURCE, source, True)['expected_rejections'], ['incorrect_a', 'incorrect_b'])

    def test_independent_pending_cut_has_its_own_minimum(self):
        path = VERIFICATION / 'optimizer_pending_negative.rs'
        source = path.read_text()
        minimum = run_suite.MIN_PENDING_OBLIGATIONS
        expected = run_suite.MIN_PENDING_NEGATIVES
        self.assertEqual(checked_summary(0, positive(minimum), path, source, minimum=minimum)['verified'], minimum)
        with self.assertRaises(ValueError): checked_summary(0, positive(minimum-1), path, source, minimum=minimum)
        with self.assertRaises(ValueError): checked_summary(0, positive(minimum), SOURCE, TEXT)
        functions = run_suite.source_functions(source)
        fns = [(line, name) for line, name in functions if name.startswith('incorrect_')]
        self.assertGreaterEqual(len(fns), expected)
        log = ''.join(f'error: postcondition not satisfied\n --> {path}:{line + 1}:1\nfailed this postcondition\n' for line, _ in fns)
        log += f'verification results:: {minimum} verified, {len(fns)} errors\n'
        self.assertEqual(set(checked_summary(1, log, path, source, True, minimum)['expected_rejections']), {name for _, name in fns})
        with self.assertRaises(ValueError): checked_summary(1, log, SOURCE, TEXT, True, minimum)

    def test_named_w03_obligations_exact_source_and_spans(self):
        minima = {'w03_seed_frame_negative.rs': 4, 'w03_string_frame_negative.rs': 9,
                  'w03_child_memories_negative.rs': 13, 'w03_utf8_scalar_negative.rs': 18,
                  'w03_utf8_text_negative.rs': 35, 'w03_argument_list_negative.rs': 42,
                  'w03_utf16_scalar_negative.rs': 23, 'w03_utf16le_stream_negative.rs': 34,
                  'w03_string_lift_negative.rs':45,'w03_utf16_ascii_negative.rs':42,'w03_latin1_negative.rs':43,'w03_number_callers_negative.rs':22,'w03_number_tree_negative.rs':30,'wasm_copy_elision_negative.rs':168,'wasm_copy_versions_negative.rs':180,'wasm_copy_sequence_negative.rs':187,'wasm_store_windows_negative.rs':176,'wasm_meter_schedule_negative.rs':188,'wasm_countdown_derived_negative.rs':168,'wasm_contiguous_fill_negative.rs':176,'wasm_contiguous_fill_wrap_negative.rs':185}
        self.assertEqual(set(minima), set(run_suite.NAMED_NEGATIVE_SOURCES))
        for filename, (digest, spans) in run_suite.NAMED_NEGATIVE_SOURCES.items():
            with self.subTest(filename=filename):
                path = VERIFICATION / filename
                source = path.read_text()
                minimum = minima[filename]
                doc = json.loads(path.with_name(filename.replace('_negative.rs', '_evidence.json')).read_text())
                run_records = doc['runs'] if filename=='w03_utf16_ascii_negative.rs' else doc
                raw = run_records['negative']['raw_output']
                self.assertEqual(run_suite.sha(source.encode()), digest)
                self.assertEqual(run_records['negative']['source_sha256'], digest)
                self.assertEqual(run_suite.sha(raw.encode()), run_records['negative']['raw_sha256'])
                if filename in ('w03_number_callers_negative.rs','w03_number_tree_negative.rs','wasm_copy_elision_negative.rs','wasm_copy_versions_negative.rs','wasm_copy_sequence_negative.rs'):
                    self.assertEqual(doc['strict_negative_postconditions'], {f'{line}:{col}':name for name,line,col in spans})
                elif filename in ('wasm_countdown_derived_negative.rs','wasm_contiguous_fill_negative.rs','wasm_contiguous_fill_wrap_negative.rs'):
                    self.assertEqual(doc['strict_negative_postconditions'],[line for _,line,_ in spans])
                elif filename in ('wasm_store_windows_negative.rs','wasm_meter_schedule_negative.rs'):
                    self.assertEqual(list(zip(doc['strict_negative_names'],doc['strict_negative_postconditions'],[13]*6)),list(spans))
                else:
                    self.assertEqual([(x['name'], x['line'], x.get('col',13)) for x in doc.get('strict_negative_postconditions',doc.get('strict_negative_spans'))], list(spans))
                self.assertEqual(run_records['negative']['exit'], 1)
                self.assertEqual(run_records['positive']['exit'], 0)
                self.assertEqual(run_suite.sha(run_records['positive']['raw_output'].encode()), run_records['positive']['raw_sha256'])
                self.assertEqual(checked_summary(0, run_records['positive']['raw_output'], path, source, minimum=minimum)['verified'], minimum)
                expected = {name for name, _, _ in spans}
                self.assertEqual(run_suite.expected_negative_functions(path, source), expected)
                # Local proof receipt was emitted from its own verification
                # directory. Project only primary path spelling to checkout
                # root, like Hosted's absolute source path. Do not alter the
                # stored raw log, claim a new solver run or weaken resolution.
                projected = raw.replace('--> '+filename+':', '--> '+str(path)+':')
                if filename=='wasm_meter_schedule_negative.rs':
                    # Exact recorded source includes two timing-only notes at
                    # the last function body; neither is a primary error.
                    self.assertEqual(projected.count('--> '+str(path)+':'), len(spans)+2)
                    self.assertEqual(projected.count('--> '+str(path)+':21:7'),2)
                    self.assertIn('note: function body check finished in 2 seconds',projected)
                else:
                    self.assertEqual(projected.count('--> '+str(path)+':'), len(spans))
                got = checked_summary(1, projected, path, source, True, minimum)
                self.assertEqual(got['expected_rejections'], sorted(expected))
                blocks = [f'error: postcondition not satisfied\n --> {path}:{line}:{col}\nfailed this postcondition\n'
                          for _, line, col in spans]
                negative_verified = run_suite.NAMED_NEGATIVE_MINIMA.get(filename, minimum)
                self.assertEqual(got['verified'], negative_verified)
                summary = f'verification results:: {negative_verified} verified, {len(spans)} errors\n'
                good = ''.join(blocks) + summary
                self.assertEqual(checked_summary(1, good, path, source, True, minimum)['expected_rejections'], sorted(expected))
                # Corrupt source identity, source name, count, primary span,
                # path, diagnostic kind/marker, duplicate/missing and exit.
                for bad_source in [source+'\n', source.replace(spans[0][0], 'renamed_false_postcondition', 1)]:
                    with self.assertRaises(ValueError): checked_summary(1, good, path, bad_source, True, minimum)
                with self.assertRaises(ValueError): run_suite.expected_negative_functions(run_suite.ROOT/'wrong'/filename, source)
                _, line, col = spans[0]
                for bad in [good.replace(f':{line}:{col}\n', f':{line}:{col+1}\n', 1),
                            good.replace(f':{line}:{col}\n', f':{line+1}:{col}\n', 1),
                            good.replace(str(path), str(path.with_name('other_negative.rs')), 1),
                            good.replace('postcondition not satisfied', 'assertion failed', 1),
                            good.replace('failed this postcondition', 'wrong marker', 1),
                            blocks[0]+''.join(blocks[:-1])+summary,
                            ''.join(blocks[:-1])+summary,
                            good.replace(f'{len(spans)} errors', f'{len(spans)-1} errors'),
                            good.replace(f'{negative_verified} verified', f'{negative_verified-1} verified')]:
                    with self.assertRaises(ValueError): checked_summary(1, bad, path, source, True, minimum)
                with self.assertRaises(ValueError): checked_summary(0, good, path, source, True, minimum)
                if filename == 'w03_argument_list_negative.rs':
                    witnesses = run_suite.NAMED_NEGATIVE_WITNESSES[filename]
                    self.assertEqual(witnesses, {'planned_one_is_valid', 'checked_element'})
                    helper_line = next(i for i, name in run_suite.source_functions(source) if name == 'checked_element')
                    bad_witness = good.replace(f':{line}:{col}\n', f':{helper_line+1}:{col}\n', 1)
                    with self.assertRaises(ValueError): checked_summary(1, bad_witness, path, source, True, minimum)
        self.assertEqual(run_suite.expected_negative_functions(SOURCE, TEXT),
                         {name for _, name in run_suite.source_functions(TEXT) if name.startswith('incorrect_')})

    def test_normalized_abstract_spool_exact_registered_obligations(self):
        import base64
        path=run_suite.SPOOL_NEGATIVE_PATH
        doc=json.loads(path.with_name('receipt.json').read_text())
        for name,meta in doc['files'].items():
            data=base64.b64decode(doc['raw_logs'][name]['content'],validate=True) if name.endswith('.log') else (path.parent/name).read_bytes()
            self.assertEqual(run_suite.sha(data),meta['sha256'])
            self.assertEqual(len(data),meta['bytes'])
        self.assertTrue(doc['publication_history']['normalized_fresh_actual'])
        self.assertTrue(doc['publication_history']['raw_log_hashes_byte_equal'])
        digest,spans=run_suite.SPOOL_NEGATIVE_RECORD
        self.assertEqual([(z['name'],z['line'],z['column']) for z in doc['actual']['negative']['intended']],list(spans))
        raw=base64.b64decode(doc['raw_logs']['negative.log']['content'],validate=True).decode()
        projected=raw.replace('--> negative.rs:', '--> '+str(path)+':')
        got=checked_summary(1,projected,path,path.read_text(),True,11)
        self.assertEqual(got['expected_rejections'],sorted(name for name,_,_ in spans))
        with self.assertRaises(ValueError): checked_summary(1,projected,path,path.read_text()+'\n',True,11)
        with self.assertRaises(ValueError): checked_summary(1,projected.replace(':6:13',':6:14',1),path,path.read_text(),True,11)
        with self.assertRaises(ValueError): checked_summary(1,projected.replace(str(path),str(path.with_name('other.rs')),1),path,path.read_text(),True,11)
        with self.assertRaises(ValueError): checked_summary(1,projected.replace('5 errors','4 errors',1),path,path.read_text(),True,11)

    def test_historical_executable_mutant_names_and_exact_spans(self):
        self.assertEqual(set(run_suite.HISTORICAL_EXECUTABLE_NEGATIVES), {'w03_discriminant_negative.rs','w03_debit_negative.rs','w03_span_negative.rs','w03_number_negative.rs','w03_realloc_slots_negative.rs'})
        path = VERIFICATION/'w03_discriminant_negative.rs'
        source = path.read_text()
        doc = json.loads((VERIFICATION/'w03_discriminant_evidence.json').read_text())
        digest, spans = run_suite.HISTORICAL_EXECUTABLE_NEGATIVES[path.name]
        self.assertEqual(run_suite.source_functions(source), [])  # not proof-fn false contracts
        self.assertEqual(run_suite.sha(source.encode()), digest)
        self.assertEqual([(x['name'],x['line'],x['column']) for x in doc['strict_negative_postconditions']], list(spans))
        raw=doc['negative']['raw_output']
        self.assertEqual(run_suite.sha(raw.encode()),doc['negative']['raw_sha256'])
        projected=raw.replace('--> '+path.name+':','--> '+str(path)+':')
        self.assertEqual(projected.count('--> '+str(path)+':'),3)
        got=checked_summary(1, projected, path, source, True, 3)
        self.assertEqual(got['expected_rejections'], sorted(name for name,_,_ in spans))
        self.assertEqual(got['verified'],3)
        with self.assertRaises(ValueError): checked_summary(1,projected,path,source.replace('fn incorrect_shrink_at_256','proof fn incorrect_shrink_at_256'),True,3)
        with self.assertRaises(ValueError): checked_summary(1,projected.replace(':9:13',':9:14',1),path,source,True,3)
        with self.assertRaises(ValueError): checked_summary(1,projected.replace(str(path),str(path.with_name('other_negative.rs')),1),path,source,True,3)
        with self.assertRaises(ValueError): checked_summary(1,projected.replace('3 errors','2 errors',1),path,source,True,3)
        with self.assertRaises(ValueError): checked_summary(1,projected.replace('postcondition not satisfied','assertion failed',1),path,source,True,3)
        with self.assertRaises(ValueError): checked_summary(0,projected,path,source,True,3)
        self.assertEqual(run_suite.expected_negative_functions(SOURCE,TEXT),
                         {name for _,name in run_suite.source_functions(TEXT) if name.startswith('incorrect_')})

    def test_recorded_historical_w03_sidecar_receipt_only(self):
        path=VERIFICATION/'w03_discriminant_sidecar_evidence.json'
        data=path.read_bytes()
        self.assertEqual(run_suite.sha(data),run_suite.HISTORICAL_W03_SIDECAR_SHA)
        doc=json.loads(data)
        self.assertTrue(run_suite.check_recorded_w03_sidecar(doc))
        for mutation in [lambda d:d['source_sha256'].update({'unexpected.rs':'0'*64}),
                         lambda d:d.update(actual_generated_producer_source='other'),
                         lambda d:d['package_manifest']['artifacts'].update({'source.rs':'0'*64}),
                         lambda d:d['source_free_directory'].append('producer.rs'),
                         lambda d:d['verification']['auto_producer'].update(exit=1),
                         lambda d:d['verification']['false_client'].update(raw_sha256='0'*64),
                         lambda d:d['negative_client'].update(line=8),
                         lambda d:d['negative_controls'].remove('modified_vir'),
                         lambda d:d['final_hardened_package_checks'].update(stale_digest='accepted')]:
            bad=copy.deepcopy(doc);mutation(bad)
            self.assertFalse(run_suite.check_recorded_w03_sidecar(bad))

    def test_historical_component_debit_exact_mutant_contract(self):
        path=VERIFICATION/'w03_debit_negative.rs'
        source=path.read_text()
        doc=json.loads((VERIFICATION/'w03_debit_evidence.json').read_text())
        digest,spans=run_suite.HISTORICAL_EXECUTABLE_NEGATIVES[path.name]
        self.assertEqual(run_suite.sha(source.encode()),digest)
        self.assertEqual(run_suite.source_functions(source),[])
        self.assertEqual([(x['name'],x['line'],x['column']) for x in doc['executable_mutants']],list(spans))
        self.assertTrue(all(x['same_result_contract'] for x in doc['executable_mutants']))
        raw=doc['negative']['raw_output'];self.assertEqual(run_suite.sha(raw.encode()),doc['negative']['raw_sha256'])
        projected=raw.replace('--> '+path.name+':','--> '+str(path)+':')
        got=checked_summary(1,projected,path,source,True,8)
        self.assertEqual(got['expected_rejections'],sorted(name for name,_,_ in spans))
        self.assertEqual(got['verified'],8)
        for bad in [projected.replace(':12:13',':12:14',1),projected.replace('8 verified','7 verified',1),projected.replace('postcondition not satisfied','assertion failed',1),projected.replace('3 errors','2 errors',1)]:
            with self.assertRaises(ValueError):checked_summary(1,bad,path,source,True,8)
        with self.assertRaises(ValueError):checked_summary(1,projected,path,source.replace('checked_sub(0)','checked_sub(cost)',1),True,8)

    def test_additional_abstract_source_spans(self):
        import base64
        for folder,num in [('spool-range',19),('reachability-math',9),('stable-filter-math',6),('earliest-error-math',13),('output-rollback-math',12),('parent-chain-math',9),('parent-bucket-math',33),('greedy-batch-math',9),('minload-math',14),('hot-cold-math',28),('load-bound-math',31),('sort-order-math',7),('emit-events-math',16),('flush-threshold-math',10),('staged-collector-math',12),('versioned-frame-math',10),('ssa-writeback-math',18),('ssa-schedule-math',26),('live-dag-math',5),('closure-math',12),('worklist-dag-math',22),('bounded-completion-math',26)]:
            path=VERIFICATION/folder/'negative.rs'; x=json.loads(path.with_name('receipt.json').read_text());digest,spans=run_suite.ABSTRACT_NEGATIVE_RECORDS[path.resolve()]
            self.assertEqual(run_suite.sha(path.read_bytes()),digest)
            self.assertEqual([(i['name'],i['line'],i['column']) for i in x['actual']['negative']['intended']],list(spans))
            raw_record=x['raw_logs']['negative.log']; raw_bytes=base64.b64decode(raw_record['base64'] if folder in ('minload-math','hot-cold-math','load-bound-math','sort-order-math','emit-events-math','flush-threshold-math','staged-collector-math','versioned-frame-math','ssa-writeback-math','ssa-schedule-math','live-dag-math','closure-math','worklist-dag-math','bounded-completion-math') else raw_record['content'],validate=True)
            if folder in ('minload-math','hot-cold-math','load-bound-math','sort-order-math','emit-events-math','flush-threshold-math','staged-collector-math','versioned-frame-math','ssa-writeback-math','ssa-schedule-math','live-dag-math','closure-math','worklist-dag-math','bounded-completion-math'):
                self.assertEqual(len(raw_bytes),raw_record['bytes']);self.assertEqual(run_suite.sha(raw_bytes),raw_record['sha256'])
            raw=raw_bytes.decode(); projected=raw.replace('--> negative.rs:', '--> '+str(path)+':')
            self.assertEqual(checked_summary(1,projected,path,path.read_text(),True,num)['expected_rejections'],sorted(n for n,_,_ in spans))
            with self.assertRaises(ValueError):checked_summary(1,projected,path,path.read_text()+'\n',True,num)
            with self.assertRaises(ValueError):checked_summary(1,projected.replace(f'{len(spans)} errors',f'{len(spans)-1} errors',1),path,path.read_text(),True,num)

    def test_historical_span_executable_mutation(self):
        path=VERIFICATION/'w03_span_negative.rs';x=json.loads((VERIFICATION/'w03_span_evidence.json').read_text());digest,spans=run_suite.HISTORICAL_EXECUTABLE_NEGATIVES[path.name]
        self.assertEqual(run_suite.sha(path.read_bytes()),digest)
        raw=x['negative']['raw_output'];self.assertEqual(run_suite.sha(raw.encode()),x['negative']['raw_sha256']);p=raw.replace('--> '+path.name+':','--> '+str(path)+':')
        self.assertEqual(checked_summary(1,p,path,path.read_text(),True,10)['expected_rejections'],sorted(n for n,_,_ in spans))
        with self.assertRaises(ValueError):checked_summary(1,p.replace(':13:13',':13:14',1),path,path.read_text(),True,10)
        with self.assertRaises(ValueError):checked_summary(1,p.replace('10 verified','9 verified',1),path,path.read_text(),True,10)

    def test_historical_number_nested_exact_mutations(self):
        path=VERIFICATION/'w03_number_negative.rs';x=json.loads((VERIFICATION/'w03_number_evidence.json').read_text());digest,spans=run_suite.HISTORICAL_EXECUTABLE_NEGATIVES[path.name]
        self.assertEqual(run_suite.sha(path.read_bytes()),digest)
        raw=x['runs']['negative']['raw_output'];self.assertEqual(run_suite.sha(raw.encode()),x['runs']['negative']['raw_sha256']);p=raw.replace('--> '+path.name+':','--> '+str(path)+':')
        self.assertEqual(checked_summary(1,p,path,path.read_text(),True,14)['expected_rejections'], sorted(n for n,_,_ in spans))
        with self.assertRaises(ValueError):checked_summary(1,p.replace(':8:17',':8:13',1),path,path.read_text(),True,14)
        with self.assertRaises(ValueError):checked_summary(1,p,path,path.read_text().replace('    fn incorrect_nonzero_padding','fn incorrect_nonzero_padding'),True,14)
        with self.assertRaises(ValueError):checked_summary(1,p.replace('14 verified','13 verified',1),path,path.read_text(),True,14)

    def test_recorded_debit_sidecar_no_new_solver(self):
        p=VERIFICATION/'w03_debit_sidecar_evidence.json';self.assertEqual(run_suite.sha(p.read_bytes()),run_suite.HISTORICAL_DEBIT_SIDECAR_SHA);x=json.loads(p.read_text());self.assertTrue(run_suite.check_recorded_debit_sidecar(x))
        for change in [lambda d:d['source_free_post'].update({'producer.rs':'0'*64}),lambda d:d['manifest']['plan'].update(producer='0'*64),lambda d:d['runs']['consumer'].update(exit=1),lambda d:d['runs']['negative'].update(raw_sha256='0'*64),lambda d:d['controls'].remove('stale-lib')]:
            bad=copy.deepcopy(x);change(bad);self.assertFalse(run_suite.check_recorded_debit_sidecar(bad))

    def test_recorded_number_sidecar_no_new_solver(self):
        import copy
        p=VERIFICATION/'w03_number_sidecar_evidence.json';self.assertEqual(run_suite.sha(p.read_bytes()),run_suite.HISTORICAL_NUMBER_SIDECAR_SHA);x=json.loads(p.read_text());self.assertTrue(run_suite.check_recorded_number_sidecar(x))
        for transform in [lambda q:q['controls'].pop(),lambda q:q['plan'].update(max_slice_len=9),lambda q:q['source_free_pre'].update({'producer.rs':'x'}),lambda q:q['initial_failure'].update(rlib_present=True),lambda q:q['manifest']['artifacts'].update({'igata_w03_number_proof.vir':'x'}),lambda q:q['runs']['negative'].update(raw_output='verification results:: 0 verified, 2 errors')]:
            q=copy.deepcopy(x);transform(q);self.assertFalse(run_suite.check_recorded_number_sidecar(q))

    def test_recorded_historical_number_callers_inventory(self):
        import copy
        p=VERIFICATION/'w03_number_callers_evidence.json';self.assertEqual(run_suite.sha(p.read_bytes()),run_suite.HISTORICAL_NUMBER_CALLERS_SHA);x=json.loads(p.read_text());self.assertTrue(run_suite.check_recorded_number_callers(x))
        for transform in [lambda q:q['actual_historical_source_inventory']['number_call_lines'].pop(),lambda q:q['actual_historical_source_inventory'].update(word_widths_in_static_sig_tables=[4,8]),lambda q:q['source_sha256'].update({'check_w03_number_callers.py':'x'})]:
            q=copy.deepcopy(x);transform(q);self.assertFalse(run_suite.check_recorded_number_callers(q))

    def test_recorded_realloc_slice_distinct_positive_witness_and_exact_mutants(self):
        import copy
        p=VERIFICATION/'w03_realloc_slots_evidence.json';self.assertEqual(run_suite.sha(p.read_bytes()),run_suite.HISTORICAL_REALLOC_SHA);j=json.loads(p.read_text());self.assertTrue(run_suite.check_recorded_realloc_origin(j))
        for name,kind,count in [('w03_realloc_slots.rs','positive',182),('w03_realloc_slots_witness.rs','canonical_positive_control',187),('w03_realloc_slots_negative.rs','negative',187)]:
            target=VERIFICATION/name;run=j[kind];raw=run['raw_output'];self.assertEqual(run_suite.sha(raw.encode()),run['raw_sha256']);self.assertEqual(run_suite.sha(target.read_bytes()),run['source_sha256']);p=raw.replace('--> '+name+':','--> '+str(target)+':')
            got=checked_summary(run['exit'],p,target,target.read_text(),kind=='negative',count);self.assertEqual(got['verified'],count)
            with self.assertRaises(ValueError):checked_summary(run['exit'],p+'\nnote: recommendation not met: value may be out of range of the target type\n',target,target.read_text(),kind=='negative',count)
            with self.assertRaises(ValueError):checked_summary(run['exit'],p.replace(f'{count} verified',f'{count+1} verified'),target,target.read_text(),kind=='negative',count)
            if kind=='negative':
                self.assertEqual(got['expected_rejections'],sorted(j['strict_negative_postconditions'].values()))
                with self.assertRaises(ValueError):checked_summary(1,p.replace(':10:13',':10:14',1),target,target.read_text(),True,187)
        for change in [lambda q:q['historical_provenance']['intervals'].update(f3=[632,844]),lambda q:q['historical_provenance'].update(wat_sha256='0'*64),lambda q:q['source_sha256'].update({'w03_realloc_slots_witness.rs':'0'*64})]:
            q=copy.deepcopy(j);change(q);self.assertFalse(run_suite.check_recorded_realloc_origin(q))

    def test_historical_generated_contract_mixed_client_strict(self):
        path=VERIFICATION/'w03_realloc_contract_evidence.json'
        self.assertEqual(run_suite.sha(path.read_bytes()),'96ce0069008d51f16c3ec2e20d715cd4c61eff779870bfee172bae56af129033')
        doc=json.loads(path.read_text());self.assertTrue(run_suite.check_recorded_realloc_contract(doc))
        target=VERIFICATION/'w03_realloc_contract_consumer_negative.rs';raw=doc['negative_verifier']['raw_output']
        log=raw.replace('--> '+target.name+':','--> '+str(target)+':').replace('::: w03_realloc_contract.rs:','::: '+str(VERIFICATION/'w03_realloc_contract.rs')+':')
        for bad in (log.replace(':7:5',':7:6',1),log.replace('precondition not satisfied','postcondition not satisfied',1),log.replace(':10:14',':10:15',1),log.replace('186 verified','185 verified'),log.replace('postcondition not satisfied','assertion failed',1)):
            with self.assertRaises(ValueError):checked_summary(1,bad,target,target.read_text(),True,186)
        for field in ('raw_sha256','source_sha256','exit'):
            bad=copy.deepcopy(doc);bad['negative_verifier'][field]='wrong';self.assertFalse(run_suite.check_recorded_realloc_contract(bad))

    def test_historical_countdown_assertion_mutants(self):
        p=VERIFICATION/'wasm_countdown_batch_fragment_evidence.json'
        self.assertEqual(run_suite.sha(p.read_bytes()),'8a3639068bad156e75893ebe8d2d66ed4b1baf55634fecea581cc8ce3ed964e9')
        doc=json.loads(p.read_text());self.assertTrue(run_suite.check_recorded_countdown_batch(doc))
        target=VERIFICATION/'wasm_countdown_batch_fragment_negative.rs';raw=doc['negative']['raw_output']
        projected=raw.replace('--> '+target.name+':','--> '+str(target)+':')
        for bad in (projected.replace(':15:12',':15:13',1),projected.replace('assertion failed','postcondition not satisfied',1),projected.replace('174 verified','173 verified'),projected+'\nnote: recommendation not met: value may be out of range of the target type\n'):
            with self.assertRaises(ValueError):checked_summary(1,bad,target,target.read_text(),True,174)
        bad=copy.deepcopy(doc);bad['shape_and_erasure']['rejects'].pop();self.assertFalse(run_suite.check_recorded_countdown_batch(bad))

    def test_exact_generic_source_registry_receipt(self):
        self._check_exact_generic_source_registry_receipt('generic-source-registry-evidence.json','9b900df10857687733fd7e90a25f278f927a0fba8fd69063dcfc17407e2944da')

    def test_exact_generic_width_registry_receipt(self):
        self._check_exact_generic_source_registry_receipt('generic-width-registry-evidence.json','2db9edd5a40cf2804d81f7595180df4468b4da49bbd5c394483d6f079d4a5a5f')

    def test_exact_generic_mixed_registry_receipt(self):
        self._check_exact_generic_source_registry_receipt('generic-mixed-registry-evidence.json','24376759acd96eedd467360868775330ee2c3c9104a07fa984aaa8b5278a3fac')

    def test_exact_generic_mixed_relation_registry_receipt(self):
        self._check_exact_generic_source_registry_receipt('generic-mixed-relation-registry-evidence.json','427243ce2a108e4e2db5783af82249f0957870f37e5b94ee818cadf3544e9a84')

    def _check_exact_generic_source_registry_receipt(self,filename,expected_sha):
        import base64
        q=VERIFICATION/'verus'/filename
        self.assertEqual(run_suite.sha(q.read_bytes()),expected_sha)
        j=json.loads(q.read_text())
        for name,x in j['families'].items():
            path=VERIFICATION/(name+'_negative.rs');source=path.read_text()
            digest,spans=run_suite.GENERIC_SOURCE_NEGATIVES[path.name]
            self.assertEqual(digest,run_suite.sha(source.encode()))
            self.assertEqual(list(spans),[tuple(y) for y in x['exact_spans']])
            self.assertEqual(x['generic_parameter'],'S')
            if 'generic_functions' in x:
                import re
                decl=re.findall(r'(?m)^proof fn (incorrect_\w+)(<S>)?\(',source)
                self.assertEqual([n for n,g in decl if g],x['generic_functions'])
                self.assertEqual([n for n,g in decl if not g],x['plain_functions'])

            self.assertEqual(run_suite.sha((VERIFICATION/(name+'_evidence.json')).read_bytes()),x['evidence_sha256'])
            self.assertEqual(run_suite.expected_negative_functions(path,source),{n for n,_,_ in spans})
            for kind,run in x['recorded_raw_logs'].items():
                b=base64.b64decode(run['base64'],validate=True);self.assertEqual(len(b),run['bytes']);self.assertEqual(run_suite.sha(b),run['sha256'])
                target=path if kind=='negative' else VERIFICATION/(name+'.rs')
                raw=b.decode().replace('--> '+target.name+':','--> '+str(target)+':')
                out=checked_summary(run['exit'],raw,target,target.read_text(),kind=='negative',run['verified'])
                self.assertEqual((out['verified'],out['errors']),(run['verified'],run['errors']))
                if kind=='negative':
                    self.assertEqual(out['expected_rejections'],sorted(n for n,_,_ in spans))
                    for bad in (raw.replace(':13',':14',1),raw.replace('postcondition not satisfied','assertion failed',1),raw.replace(f"{len(spans)} errors",f"{len(spans)-1} errors",1)):
                        with self.assertRaises(ValueError):checked_summary(1,bad,path,source,True,run['verified'])
                    for bad in (source.replace('<S>','<T>',1),source.replace('<S>','',1),source+'\n'):
                        with self.assertRaises(ValueError):run_suite.expected_negative_functions(path,bad)
                    with self.assertRaises(ValueError):run_suite.expected_negative_functions(VERIFICATION/'wrong'/path.name,source)
        self.assertEqual(run_suite.expected_negative_functions(VERIFICATION/'unknown_negative.rs','proof fn incorrect_unknown<S>() {}'),set())

    def test_exact_mixed_memory_generic_o_registry_receipt(self):
        import base64
        q=VERIFICATION/'verus'/'generic-mixed-memory-registry-evidence.json'
        self.assertEqual(run_suite.sha(q.read_bytes()),'e5a37494688da8d3fa441ed220f2def37a8dd894b2e129e39e07d4a2413ca3b7')
        x=json.loads(q.read_text())['families']['wasm_simd_mixed_memory_steps']
        path=VERIFICATION/'wasm_simd_mixed_memory_steps_negative.rs';source=path.read_text()
        dg,spans=run_suite.GENERIC_SOURCE_NEGATIVES[path.name]
        self.assertEqual(dg,run_suite.sha(source.encode()))
        self.assertEqual(x['generic_parameter'],'O')
        self.assertEqual(list(spans),[tuple(y) for y in x['exact_spans']])
        self.assertEqual(run_suite.sha((VERIFICATION/'wasm_simd_mixed_memory_steps_evidence.json').read_bytes()),x['evidence_sha256'])
        self.assertEqual(run_suite.expected_negative_functions(path,source),{n for n,_,_ in spans})
        for kind,run in x['recorded_raw_logs'].items():
            b=base64.b64decode(run['base64'],validate=True)
            self.assertEqual(len(b),run['bytes']);self.assertEqual(run_suite.sha(b),run['sha256'])
            target=path if kind=='negative' else VERIFICATION/'wasm_simd_mixed_memory_steps.rs'
            raw=b.decode().replace('--> '+target.name+':','--> '+str(target)+':')
            out=checked_summary(run['exit'],raw,target,target.read_text(),kind=='negative',run['verified'])
            self.assertEqual((out['verified'],out['errors']),(run['verified'],run['errors']))
            if kind=='negative':
                self.assertEqual(out['expected_rejections'],sorted(n for n,_,_ in spans))
                for bad in (raw.replace(':13',':14',1),raw.replace('postcondition not satisfied','assertion failed',1),raw.replace('8 errors','7 errors',1)):
                    with self.assertRaises(ValueError):checked_summary(1,bad,path,source,True,199)
        for bad in (source.replace('<O>','<S>',1),source.replace('<O>','',1),source+'\n'):
            with self.assertRaises(ValueError):run_suite.expected_negative_functions(path,bad)
        with self.assertRaises(ValueError):run_suite.expected_negative_functions(VERIFICATION/'wrong'/path.name,source)
        self.assertEqual(run_suite.expected_negative_functions(VERIFICATION/'unknown_negative.rs','proof fn incorrect_unknown<O>() {}'),set())

    def test_exact_typed_ref_math_registry_receipt(self):
        import base64
        q=VERIFICATION/'verus'/'mixed-typed-ref-registry-evidence.json'
        self.assertEqual(run_suite.sha(q.read_bytes()),'993fb773f7babe5376c5fb391dd1095d9ddd92a74217c95aa451b8fe2e0e674d')
        x=json.loads(q.read_text());path=VERIFICATION/'wasm_simd_mixed_typed_ref_steps_negative.rs'
        dg,spans=run_suite.ABSTRACT_NEGATIVE_RECORDS[path.resolve()]
        self.assertEqual(dg,run_suite.sha(path.read_bytes()))
        self.assertEqual(list(spans),[tuple(s) for s in x['exact_spans']])
        self.assertEqual(run_suite.sha((VERIFICATION/'wasm_simd_mixed_typed_ref_steps_evidence.json').read_bytes()),x['evidence_sha256'])
        self.assertEqual(run_suite.expected_negative_functions(path,path.read_text()),{n for n,_,_ in spans})
        for k,run in x['recorded_raw_logs'].items():
            b=base64.b64decode(run['base64'],validate=True)
            self.assertEqual(len(b),run['bytes']);self.assertEqual(run_suite.sha(b),run['sha256'])
            target=path if k=='negative' else VERIFICATION/'wasm_simd_mixed_typed_ref_steps.rs'
            raw=b.decode().replace('--> '+target.name+':','--> '+str(target)+':')
            summary=checked_summary(run['exit'],raw,target,target.read_text(),k=='negative',218)
            self.assertEqual((summary['verified'],summary['errors']),(run['verified'],run['errors']))
            if k=='negative':
                self.assertEqual(summary['expected_rejections'],sorted(n for n,_,_ in spans))
                for bad in (raw.replace(':13',':14',1),raw.replace('9 errors','8 errors',1),raw.replace('postcondition not satisfied','assertion failed',1)):
                    with self.assertRaises(ValueError):checked_summary(1,bad,path,path.read_text(),True,218)
        with self.assertRaises(ValueError):run_suite.expected_negative_functions(path,path.read_text()+'\n')

    def test_exact_resolved_ref_concat_footer_receipt(self):
        import base64
        q=VERIFICATION/'verus'/'mixed-ref-concat-registry-evidence.json'
        self.assertEqual(run_suite.sha(q.read_bytes()),'8a37497af4064bc647a2e28d7dad030ff8255118c838b30967189efd5da32b27')
        x=json.loads(q.read_text());path=VERIFICATION/'wasm_simd_resolved_ref_memory_concat_negative.rs'
        dg,spans=run_suite.ABSTRACT_NEGATIVE_RECORDS[path.resolve()]
        self.assertEqual(dg,run_suite.sha(path.read_bytes()))
        self.assertEqual(list(spans),[tuple(y) for y in x['exact_spans']])
        self.assertEqual(run_suite.sha((VERIFICATION/'wasm_simd_resolved_ref_memory_concat_evidence.json').read_bytes()),x['evidence_sha256'])
        for k,run in x['recorded_raw_logs'].items():
            b=base64.b64decode(run['base64'],validate=True);self.assertEqual(len(b),run['bytes']);self.assertEqual(run_suite.sha(b),run['sha256'])
            target=path if k=='negative' else VERIFICATION/'wasm_simd_resolved_ref_memory_concat.rs'
            raw=b.decode().replace('--> '+target.name+':','--> '+str(target)+':')
            got=checked_summary(run['exit'],raw,target,target.read_text(),k=='negative',236)
            self.assertEqual((got['verified'],got['errors']),(run['verified'],run['errors']))
            if k=='negative':
                self.assertEqual(got['expected_rejections'],sorted(n for n,_,_ in spans))
                self.assertTrue(raw.rstrip().endswith('verification results:: 236 verified, 7 errors\n'+x['only_ordinary_terminal_footer']))
                self.assertEqual(raw.count('error: aborting due to'),1)
                for bad in (raw.replace(':13',':14',1),raw.replace('7 errors','6 errors',1),raw.replace('postcondition not satisfied','assertion failed',1)):
                    with self.assertRaises(ValueError):checked_summary(1,bad,path,path.read_text(),True,236)

    def test_exact_resolved_extended_load_registry(self):
        import base64
        q=VERIFICATION/'verus'/'resolved-extended-registry-evidence.json'
        self.assertEqual(run_suite.sha(q.read_bytes()),'689703eff5dede7906d5288543e6947164e0d49c4f7128cb8ba6f960dc85c8af')
        x=json.loads(q.read_text());path=VERIFICATION/'wasm_simd_resolved_extended_load_negative.rs'
        dg,spans=run_suite.ABSTRACT_NEGATIVE_RECORDS[path.resolve()]
        self.assertEqual(dg,run_suite.sha(path.read_bytes()))
        self.assertEqual(list(spans),[tuple(y) for y in x['exact_spans']])
        self.assertEqual(run_suite.sha((VERIFICATION/'wasm_simd_resolved_extended_load_evidence.json').read_bytes()),x['evidence_sha256'])
        for k,run in x['recorded_raw_logs'].items():
            b=base64.b64decode(run['base64'],validate=True)
            self.assertEqual(len(b),run['bytes']);self.assertEqual(run_suite.sha(b),run['sha256'])
            target=path if k=='negative' else VERIFICATION/'wasm_simd_resolved_extended_load.rs'
            raw=b.decode().replace('--> '+target.name+':','--> '+str(target)+':')
            got=checked_summary(run['exit'],raw,target,target.read_text(),k=='negative',427)
            self.assertEqual((got['verified'],got['errors']),(run['verified'],run['errors']))
            for bad in (raw.replace('427 verified','426 verified',1),raw.replace('wasm_semantics.rs:2688:5','alien.rs:2688:5',1),raw+'warning: unknown\n'):
                with self.assertRaises(ValueError):checked_summary(run['exit'],bad,target,target.read_text(),k=='negative',427)
            if k=='negative':
                self.assertEqual(got['expected_rejections'],sorted(n for n,_,_ in spans))
                with self.assertRaises(ValueError):checked_summary(1,raw.replace('10 previous errors','9 previous errors'),path,path.read_text(),True,427)

    def test_wait_notify_rank_exact_offline_parser(self):
        import subprocess
        t=VERIFICATION/'tla';control=json.loads((t/'wait_notify_rank_parser_controls.json').read_text())
        self.assertEqual(run_suite.sha((t/'verify_wait_notify_rank.py').read_bytes()),control['runner_sha256'])
        self.assertEqual(run_suite.sha((t/'wait_notify_rank_evidence.json').read_bytes()),control['historical_receipt_sha256'])
        result=subprocess.run([sys.executable,'-B',str(t/'verify_wait_notify_rank.py'),'--self-test'],capture_output=True,check=True)
        self.assertEqual(run_suite.sha(result.stdout),control['stdout_sha256'])
        self.assertEqual(json.loads(result.stdout),{'recorded_actual_replays':2,'rejected_controls':25,'timing_pair_optional':1})

    def test_complete_extension_negative_source_inventory(self):
        import ast
        module=ast.parse(Path(run_suite.__file__).read_text())
        fn=next(n for n in module.body if isinstance(n,ast.FunctionDef) and n.name=='proof_suite')
        ext=next(n.value for n in fn.body if isinstance(n,ast.Assign) and any(isinstance(t,ast.Name) and t.id=='extensions' for t in n.targets))
        for entry in ext.elts:
            for pair in entry.elts[2].elts:
                path_expr,minimum=pair.elts
                self.assertIsInstance(path_expr,ast.BinOp);self.assertIsInstance(path_expr.left,ast.Name);self.assertEqual(path_expr.left.id,'VERIFICATION')
                path=VERIFICATION/ast.literal_eval(path_expr.right)
                count=len(run_suite.expected_negative_functions(path,path.read_text()))
                if path.name in run_suite.NAMED_NEGATIVE_SOURCES or path.name in run_suite.GENERIC_SOURCE_NEGATIVES:self.assertEqual(count,ast.literal_eval(minimum),path.name)
                else:self.assertGreaterEqual(count,ast.literal_eval(minimum),path.name)

    def test_historical_countdown_dispatch_postconditions(self):
        p=VERIFICATION/'wasm_countdown_dispatch_frame_evidence.json'
        self.assertEqual(run_suite.sha(p.read_bytes()),'05f4104327c4ce17e5fe186a1439c3ec0876cf39cd74b10e1331156d49b02ab0')
        doc=json.loads(p.read_text());self.assertTrue(run_suite.check_recorded_countdown_dispatch(doc))
        target=VERIFICATION/'wasm_countdown_dispatch_frame_negative.rs';raw=doc['negative']['raw_output']
        projected=raw.replace('--> '+target.name+':','--> '+str(target)+':')
        for bad in (projected.replace(':6:13',':6:14',1),projected.replace('postcondition not satisfied','assertion failed',1),projected.replace('175 verified','174 verified')):
            with self.assertRaises(ValueError):checked_summary(1,bad,target,target.read_text(),True,175)
        bad=copy.deepcopy(doc);bad['historical_origin']['part_bytes']-=1;self.assertFalse(run_suite.check_recorded_countdown_dispatch(bad))

    def test_actual_receipt_versions_distinguish_known_schema(self):
        pin = f'Verus\n  Version: {run_suite.VERSION}\n  Toolchain: 1.100.1-x86_64-unknown-linux-gnu'
        self.assertTrue(run_suite.artifact_version_matches({'verus_version':pin}, 'predicate'))
        self.assertTrue(run_suite.artifact_version_matches({'verifier_version':pin}, 'compiler'))
        self.assertFalse(run_suite.artifact_version_matches({'verifier_version':pin}, 'predicate'))
        self.assertFalse(run_suite.artifact_version_matches({'verus_version':pin.replace('1.100.1','1.101.0')}, 'predicate'))
        self.assertFalse(run_suite.artifact_version_matches({}, 'compiler'))

    def test_reusable_typed_scalar_sidecar_requires_correct_origin_and_mutants(self):
        doc = json.loads((VERIFICATION / 'typed_scalar_sidecar_evidence.json').read_text())['actual']
        origin = doc['identity']['original_verified_receipt_sha256']
        self.assertTrue(run_suite.check_typed_scalar_sidecar_receipt(doc, origin))
        self.assertFalse(run_suite.check_typed_scalar_sidecar_receipt(doc, 'wrong'))
        rejected = copy.deepcopy(doc)
        rejected['source_free_downstream']['results']['wrong_fuel']['diagnostics'] = ['timeout']
        self.assertFalse(run_suite.check_typed_scalar_sidecar_receipt(rejected, origin))
        rejected = copy.deepcopy(doc)
        rejected['identity_negative_controls'].pop('changed_input')
        self.assertFalse(run_suite.check_typed_scalar_sidecar_receipt(rejected, origin))
        rejected = copy.deepcopy(doc)
        rejected['producer_export']['errors'] = 1
        self.assertFalse(run_suite.check_typed_scalar_sidecar_receipt(rejected, origin))

    def test_countdown_failure_requires_exact_parent_and_intended_controls(self):
        doc = json.loads((VERIFICATION/'countdown_failure_initial_evidence.json').read_text())['actual']
        parent = json.loads((VERIFICATION/'typed_control_initial_evidence.json').read_text())['actual']
        self.assertTrue(run_suite.check_countdown_failure_receipt(doc,parent))
        bad = copy.deepcopy(doc)
        bad['results']['wrong_progress']['diagnostics'] = ['timeout']
        self.assertFalse(run_suite.check_countdown_failure_receipt(bad,parent))
        bad = copy.deepcopy(doc)
        bad['ordinary_generated_hashes']['src/part0.rs'] = 'different'
        self.assertFalse(run_suite.check_countdown_failure_receipt(bad,parent))
        bad = copy.deepcopy(doc)
        bad['results']['wrong_remaining']['verified'] += 1
        self.assertFalse(run_suite.check_countdown_failure_receipt(bad,parent))

    def test_countdown_failure_frame_requires_exact_predecessor_and_controls(self):
        doc = json.loads((VERIFICATION/'countdown_failure_frame_evidence.json').read_text())['actual']
        prior = json.loads((VERIFICATION/'countdown_failure_initial_evidence.json').read_text())['actual']
        parent = json.loads((VERIFICATION/'typed_control_initial_evidence.json').read_text())['actual']
        self.assertTrue(run_suite.check_countdown_failure_frame_receipt(doc, parent, prior))
        bad = copy.deepcopy(doc)
        bad['prior_failure_overlay_sha256'] = 'different'
        self.assertFalse(run_suite.check_countdown_failure_frame_receipt(bad, parent, prior))
        bad = copy.deepcopy(doc)
        bad['results']['wrong_raw_argument']['diagnostics'] = ['timeout']
        self.assertFalse(run_suite.check_countdown_failure_frame_receipt(bad, parent, prior))
        bad = copy.deepcopy(doc)
        bad['results']['wrong_exit_temporary']['marker'] = 'unrelated'
        self.assertFalse(run_suite.check_countdown_failure_frame_receipt(bad, parent, prior))
        bad = copy.deepcopy(prior)
        bad['status'] = 'unverified'
        self.assertFalse(run_suite.check_countdown_failure_frame_receipt(doc, parent, bad))

    def test_typed_store_requires_reused_identity_and_exact_mutants(self):
        doc = json.loads((VERIFICATION/'typed_store_initial_evidence.json').read_text())
        parent = json.loads((VERIFICATION/'typed_control_initial_evidence.json').read_text())['actual']
        for kind,row in doc['modules'].items():
            actual = row['actual']
            digest = actual['reused_verified_source_receipt_sha256']
            self.assertTrue(run_suite.check_typed_store_receipt(actual,parent,digest,kind))
            self.assertFalse(run_suite.check_typed_store_receipt(actual,parent,'wrong',kind))
            bad = copy.deepcopy(actual)
            bad['dispatchers']['0']['results']['wrong_fuel']['exit'] = 0
            self.assertFalse(run_suite.check_typed_store_receipt(bad,parent,digest,kind))
            bad = copy.deepcopy(actual)
            bad['functions'][0]['dispatcher_index'] = 5
            self.assertFalse(run_suite.check_typed_store_receipt(bad,parent,digest,kind))

    def test_i32_extra_actual_source_and_diagnostic_gate(self):
        doc = json.loads((VERIFICATION/'i32-extra-evidence.json').read_text())['proof']
        parent = json.loads((VERIFICATION/'typed_control_initial_evidence.json').read_text())['actual']
        digest = doc['reused_source_receipt_sha256']
        self.assertTrue(run_suite.check_i32_extra_receipt(doc,parent,digest))
        self.assertFalse(run_suite.check_i32_extra_receipt(doc,parent,'different'))
        mutant = copy.deepcopy(doc)
        mutant['operators']['shr_s']['results']['wrong_fuel']['diagnostics'] = ['timeout']
        self.assertFalse(run_suite.check_i32_extra_receipt(mutant,parent,digest))

    def test_optimizer_resolve_gate_rejects_wrong_or_missing_obligations(self):
        doc = json.loads((VERIFICATION/'optimizer_resolve_initial_evidence.json').read_text())
        self.assertTrue(run_suite.check_optimizer_resolve_receipt(doc))
        mutant = copy.deepcopy(doc)
        mutant['cases']['wrong_side']['intended_rejections'] = 1
        self.assertFalse(run_suite.check_optimizer_resolve_receipt(mutant))
        mutant = copy.deepcopy(doc)
        mutant['source_sha256'] = 'different'
        self.assertFalse(run_suite.check_optimizer_resolve_receipt(mutant))

    def test_actual_float_reinterpret_receipt(self):
        doc = json.loads((VERIFICATION/'float_reinterpret_initial_evidence.json').read_text())['proof']
        self.assertTrue(run_suite.check_float_reinterpret_receipt(doc))
        bad = copy.deepcopy(doc)
        bad['operators']['i64_to_f64']['results']['wrong_value']['diagnostics']=['timeout']
        self.assertFalse(run_suite.check_float_reinterpret_receipt(bad))
        bad = copy.deepcopy(doc)
        bad['source_hashes']['wasm_float_bits.rs']='different'
        self.assertFalse(run_suite.check_float_reinterpret_receipt(bad))

    def test_optimizer_terminal_actual_vs_independent_gate(self):
        d = json.loads((VERIFICATION/'optimizer_terminal_initial_evidence.json').read_text())
        self.assertTrue(run_suite.check_optimizer_terminal_receipt(d))
        bad = copy.deepcopy(d)
        bad['actual_literal_verus_status'] = 'verified'
        self.assertFalse(run_suite.check_optimizer_terminal_receipt(bad))
        bad = copy.deepcopy(d)
        bad['cases']['literal_models_negative']['intended_postconditions'].pop()
        self.assertFalse(run_suite.check_optimizer_terminal_receipt(bad))

    def test_temporal_receipt_must_match_current_source_and_overlay(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            v = root / 'verification'
            tla = v / 'tla'
            tla.mkdir(parents=True)
            old = {'status':'verified_projected_reply_fragments',
                   'igata_source_pin':{'commit':'old','files':{'runtime':{'sha256':'old'}}},
                   'upstream':{'sources':{'source':'same'}}, 'worker_model_sha256':'model',
                   'template_sha256':'template', 'cases': {'positive': {'exit':0,'errors':0,'verified':155,'overlay_sha256':'exact','log_sha256':'log'}}}
            current = copy.deepcopy(old)
            current['igata_source_pin'] = {'commit':'new-local','files':{'runtime':{'sha256':'new'}}}
            (tla/'worker_reply_initial_evidence.json').write_text(json.dumps(old))
            (tla/'worker_reply_runtime_new_evidence.json').write_text(json.dumps(current))
            located = copy.deepcopy(current)
            located['igata_source_pin']['commit'] = 'integrated'
            with patch.object(run_suite,'ROOT',root), patch.object(run_suite,'VERIFICATION',v):
                _, path = matching_temporal_receipt('worker_reply',located)
                self.assertEqual(path, 'verification/tla/worker_reply_runtime_new_evidence.json')
                located['cases']['positive']['overlay_sha256'] = 'different'
                with self.assertRaises(ValueError): matching_temporal_receipt('worker_reply',located)


if __name__ == '__main__':
    unittest.main()
