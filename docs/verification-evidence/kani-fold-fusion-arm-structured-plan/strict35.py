"""Fail closed on actual selector candidate logs; neither compiles nor calls Kani."""

from hashlib import sha256
import re
ANSI=re.compile(r'\x1b\[[0-?]*[ -/]*[@-~]')
TAG='igata_fold_fusion_actual_tags'
META='igata_fold_fusion_all_row_metadata'
OUT='igata_fold_fusion_unaffected_rows'
EXPECT={'positive':None,'wrong_selector':TAG,'wrong_action':TAG,'wrong_metadata':META}
COVERS=('iget index 1','iget index 2','iget index 3','matching local.set','different local.set','previous local.get','previous local.tee','previous nop','previous i32.const')
HEAD=re.compile(r'(?m)^[ \t]*Check (\d+): ([^\r\n]+)\r?$')
def check(c,msg):
    if not c:raise ValueError(msg)
def required_unique(pattern,text,description):
    m=re.findall(pattern,text,re.M)
    check(len(m)==1,description)
    return m[0]
def parse_kani(name,code,raw):
    # Actual output bytes hashed before ANSI stripping. One harness only.
    bad=EXPECT[name];text=ANSI.sub('',raw.decode('utf-8','strict'));rows=[];headers=list(HEAD.finditer(text))
    check(headers and len(headers)==len(re.findall(r'(?m)^[ \t]*Check[ \t]+[^\r\n]+',text)),'missing or malformed property headers')
    ids=[m.group(1) for m in headers];check(len(ids)==len(set(ids)),'duplicate property index')
    for i,m in enumerate(headers):
        end=headers[i+1].start() if i+1<len(headers) else len(text)
        b=text[m.end():end];status=required_unique(r'^[ \t]*- Status:[ \t]*([A-Z_]+)[ \t]*\r?$',b,'missing/duplicate property status')
        desc=required_unique(r'^[ \t]*- Description:[ \t]*([^\r\n]+)\r?$',b,'missing/duplicate property description').strip()
        check(status in ('SUCCESS','FAILURE','UNREACHABLE','SATISFIED'),'unaccepted property status');rows.append((status,desc))
    verdicts=re.findall(r'^[ \t]*VERIFICATION:- (SUCCESSFUL|FAILED)[ \t]*\r?$',text,re.M)
    check(verdicts==(['FAILED'] if bad else ['SUCCESSFUL']),'summary missing/duplicated/contradictory')
    check(code==(1 if bad else 0),'unexpected process exit')
    for label in [TAG,META,OUT]:
        expected='FAILURE' if label==bad else 'SUCCESS'
        matches=[status for status,desc in rows if exact_label(label,desc)]
        check(matches==[expected],'named assertion absent, duplicated, or inactive: '+label)
    sat=[d for s,d in rows if s=='SATISFIED']
    for cov in COVERS:
        matching=[s for s,d in rows if exact_label(cov,d)]
        check(matching==['SATISFIED'],'named cover absent, duplicated, or not satisfied: '+cov)
    check(len(sat)==9 and sum(s=='FAILURE' for s,_ in rows)==(1 if bad else 0),'unexpected cover or failure')
    # Do not accept an unrelated timeout, checker failure or unsupported run because an early summary matched.
    check(not re.search(r'(?im)^(?:error(?:\[[^\]]+\])?:|(?:verification|solver|cbmc)\s+(?:timed out|failed to run)|(?:timed out|timeout)\b|warning:[^\n]*(?:unsupported|unsound|incomplet)|[^\n]*(?:unsupported construct|unsupported feature)[^\n]*)',text),'tool error')
    return dict(exit=code,properties=len(rows),covers_satisfied=list(COVERS),failed_property=bad,raw_sha256=sha256(raw).hexdigest())
def exact_label(label,desc):
    # Kani 0.69's previously observed explicit-message format is a quoted label.
    # Permit the same unquoted value only, not another property's prose mentioning its name.
    return desc==label or desc=='"'+label+'"'
def parse_ordinary(name,code,raw):
    bad=EXPECT[name];text=ANSI.sub('',raw.decode('utf-8','strict'))
    lines=text.splitlines()
    check(code==(101 if bad else 0),'unexpected ordinary process exit')
    check(lines.count('running 1 test')==1 and len(re.findall(r'(?m)^running \d+ tests?\s*$',text))==1,'test inventory')
    proper='FAILED' if bad else 'ok'
    check(lines.count('test ordinary::four_row_wiring ... '+proper)==1,'wrong test result')
    summaries=re.findall(r'(?m)^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out;[^\r\n]*$',text)
    check(summaries==[(proper,'0' if bad else '1','1' if bad else '0','0','0','0')],'test summary')
    panics=re.findall(r"(?m)^thread 'ordinary::four_row_wiring'(?: \(\d+\))? panicked at [^\r\n]+:\r?\n([^\r\n]+)",text)
    check(panics==([bad] if bad else []),'ordinary oracle panic')
    check(text.count(' panicked at ')==(1 if bad else 0),'unexpected additional panic')
    return dict(exit=code,mode='ordinary_finite_wiring',cases_completed=None if bad else 270,failed_property=bad,raw_sha256=sha256(raw).hexdigest())
MATERIAL={'positive':'37a73f6a7543f675ebed816595be0f93f0127621fafe7c80301e39cfe9c901d0','wrong_selector':'0f13686edb2a124695b434d6fa63cd5c3564b61d3a277247a816009855fba5b4','wrong_action':'13c2c58c0e4e888f6a25fa28b135e3846a8f95eeb660dd78378b68948d1c3fb4','wrong_metadata':'ace76eb7b09e97f6f22845a5927dfdb7e60ad3428a64a237f6c7be57f7cea0c9'}
MANIFEST='ba5855cfa8cf6123d48b44b48df071677ab874238307a7f7fbabdee85f90abce'
LOCK='43b2860804ca3b0273ff1d2bce1214744e194b2d0cb4e7a5d15dd6795c979737'
def parse_case(mode,name,code,raw,identity):
    """The runner, not this parser, must derive identity observations from the actual process/material."""
    check(mode in ('ordinary','kani') and name in EXPECT,'unknown case')
    check(isinstance(raw,bytes) and type(code) is int and isinstance(identity,dict),'malformed inputs')
    for key,expected in (('source',MATERIAL[name]),('manifest',MANIFEST),('lock',LOCK)):
        for phase in ('before','after'):
            check(identity.get(key+'_'+phase+'_sha256')==expected,'wrong case material '+key+'/'+phase)
    check(identity.get('cwd_is_candidate') is True,'incorrect command directory')
    if mode=='ordinary':
        check(identity.get('package_id_is_candidate') is True and identity.get('test_artifact_fresh') is False,'missing actual fresh package build')
        digest=identity.get('test_artifact_sha256')
        check(isinstance(digest,str) and re.fullmatch('[0-9a-f]{64}',digest),'invalid ordinary artifact identity')
    else:check(identity.get('harness_is_candidate') is True and identity.get('target_is_case_bound') is True,'unbound model checking target')
    out={'candidate_source_sha256':MATERIAL[name],**(parse_ordinary if mode=='ordinary' else parse_kani)(name,code,raw)}
    if mode=='ordinary':out['test_artifact_sha256']=digest
    return out
def aggregate(rows):
    """Validate all 8 (mode,name,actual_exit,raw_bytes,identity) records. Contains no local paths or raw data."""
    accepted={}
    for mode,name,code,raw,identity in rows:
        key=mode+'/'+name
        check(key not in accepted,'duplicate case')
        accepted[key]=parse_case(mode,name,code,raw,identity)
    check(set(accepted)=={mode+'/'+n for n in EXPECT for mode in ('ordinary','kani')},'incomplete eight-case inventory')
    # Mutants 1 and 2 intentionally share the failing assertion. Distinct verified binaries are mandatory.
    check(len({accepted['ordinary/'+n]['test_artifact_sha256'] for n in EXPECT})==4,'reused ordinary artifact')
    return {'schema':1,'verified_case_count':len(accepted),'ordinary_positive_wiring_count':270,'scope':'pinned four-row selector, five admitted wasmparser input shapes, not the whole compiler','cases':accepted}
