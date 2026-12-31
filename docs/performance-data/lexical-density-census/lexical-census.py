"""Portable read-only lexical census recipe; never generate or write source.

Adapts only the two paths from the actual bounded retained-tree scan into
arguments. Actual numbers are in the separately preserved observed stdout.
"""
import argparse,re,json,hashlib,resource,time,collections
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--existing-generated-root',required=True,type=Path);p.add_argument('--c09-evidence',required=True,type=Path);a=p.parse_args()
resource.setrlimit(resource.RLIMIT_CPU,(5,5))
start=time.monotonic()
root=a.existing_generated_root
prior=a.c09_evidence.read_bytes()
assert hashlib.sha256(prior).hexdigest()=='bcd5c72ecaa014e4f4d6e831f8593467a3146da47cae04a7d94c0ccbb4b729c5'
info=json.loads(prior)['fixtures']
pat=re.compile(rb'\)\.(wrapping_add|wrapping_sub|wrapping_mul|wrapping_shl|wrapping_shr|rotate_left|rotate_right)\(')
suffix=((b' as u32','i32',False),(b' as u64','i64',False),(b' as i32','i32',True),(b' as i64','i64',True))
actual_add={'mpy':9920,'qjs':23194,'graphviz':25964,'sqlite3':16515,'lua':11580}
baseline_gap={'mpy':1291367,'qjs':934471,'graphviz':0,'sqlite3':1329224,'lua':0}
names=tuple(actual_add)
def close_left(d,p):
    dep=0
    for i in range(p,max(-1,p-4097),-1):
        c=d[i]
        if c==41:dep+=1
        elif c==40:
            dep-=1
            if not dep:return i
    return None
def close_right(d,p):
    dep=0
    for i in range(p,min(len(d),p+4097)):
        c=d[i]
        if c==40:dep+=1
        elif c==41:
            dep-=1
            if not dep:return i
    return None
out={}
for n in names:
    counts=collections.Counter();savings=collections.Counter();reject=collections.Counter();methods=collections.Counter();total=0;files=0
    for p in sorted((root/n/'src').glob('part*.rs')):
        data=p.read_bytes();total+=len(data);files+=1
        for m in pat.finditer(data):
            method=m[1].decode();methods[method]+=1
            left=close_left(data,m.start());right=close_right(data,m.end()-1)
            if left is None or right is None:reject['unbalanced_or_over_limit']+=1;continue
            raw_l=data[left+1:m.start()];raw_r=data[m.end():right]
            typed=next(((s,w,sgn) for s,w,sgn in suffix if raw_l.endswith(s)),None)
            if typed is None:reject['lhs_shell']+=1;continue
            cast,width,signed=typed
            if signed and method!='wrapping_shr':reject['signed_other']+=1;continue
            rhs=b' as u32' if method in ('wrapping_shl','wrapping_shr','rotate_left','rotate_right') else cast
            tail=(b' as u32 as u64' if width=='i32' else b' as u64 as u64') if signed else b' as u64'
            if not raw_r.endswith(rhs) or data[right+1:right+1+len(tail)]!=tail:
                reject['rhs_or_tail_shell']+=1;continue
            tailend=right+1+len(tail)
            if tailend<len(data) and (data[tailend:tailend+1].isalnum() or data[tailend]==95):
                reject['tail_token_boundary']+=1;continue
            lhs=raw_l[:-len(cast)];rx=raw_r[:-len(rhs)]
            if not lhs or not rx or any(c in lhs or c in rx for c in (b'"',b"'",b'//',b'/*')):
                reject['empty_or_quoted_operand']+=1;continue
            op={'wrapping_add':'add','wrapping_sub':'sub','wrapping_mul':'mul','wrapping_shl':'shl','wrapping_shr':'shr_s' if signed else 'shr_u','rotate_left':'rotl','rotate_right':'rotr'}[method]
            key=width+'.'+op;helper='wasm_'+width+'_'+op
            delta=tailend-left-len(lhs)-len(rx)-len(helper)-3
            counts[key]+=1;savings[key]+=delta
    expected=info[n+'.wasm']['generated_rust_aggregate']['part_rs_bytes'];assert total==expected and files>0
    assert sum(methods.values())==sum(counts.values())+sum(reject.values())
    full=sum(savings.values());without_add=full-savings['i32.add']
    out[n]={'part_files':files,'part_bytes':total,'match_counts':dict(sorted(counts.items())),'gross_lexical_envelope_bytes':dict(sorted(savings.items())),'all_method_markers':dict(sorted(methods.items())),'unadmitted_marker_counts':dict(sorted(reject.items())),'i32_add_exact_G_R_crosscheck':{'census':counts['i32.add'],'prior_actual_helper_call_count':actual_add[n],'equal':counts['i32.add']==actual_add[n]},'gross_all_matched_bytes':full,'gross_excluding_i32_add_bytes':without_add,'original_main_long_gap_bytes':baseline_gap[n]}
r=resource.getrusage(resource.RUSAGE_SELF);elapsed=time.monotonic()-start
print(json.dumps({'scope':'read_only_lexical_typed_shell_aggregate_not_AST_or_binary_provenance','C09_evidence_sha256':hashlib.sha256(prior).hexdigest(),'workloads':out,'cpu_s':r.ru_utime+r.ru_stime,'wall_s':elapsed,'new_generation':False,'file_write':False,'assumptions':'Balanced parenthesis shell only; fixed helper names; no helper definitions/overheads or overlap accounting, no runtime/semantic claim.'},sort_keys=True))
