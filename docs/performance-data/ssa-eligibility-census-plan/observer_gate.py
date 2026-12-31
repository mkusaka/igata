#!/usr/bin/env python3
"""Strict private-record census. No Rust execution or emitted-source transformation."""
import hashlib,json,re,stat
from collections import Counter
from pathlib import Path
MAX_U64=(1<<64)-1
KINDS=('slot','bits','term','word','choice','word_choice')
REASONS=('unproven_integer','noncontiguous','empty','region_limit','unsupported_kind','unsupported_expression')
def require(ok,message):
    if not ok:raise ValueError(message)
def integer(x):return type(x) is int and x>=0
def canonical(x):return json.dumps(x,sort_keys=True,separators=(',',':'),ensure_ascii=True).encode()
def digest(x):return hashlib.sha256(canonical(x)).hexdigest()
def load_json(path):
    require(path.is_file() and not path.is_symlink() and path.stat().st_size<=64*1024**2,'private record file bound')
    def pairs(items):
        out={}
        for k,v in items:
            require(k not in out,'duplicate JSON key');out[k]=v
        return out
    return json.loads(path.read_text(),object_pairs_hook=pairs)
class Unsupported(ValueError):pass
def parse_expr(s,slots):
    pos=0;nodes=0
    def consume(t):
        nonlocal pos
        if not s.startswith(t,pos):raise Unsupported('expected exact grammar')
        pos+=len(t)
    def expr(depth):
        nonlocal pos,nodes
        nodes+=1
        if depth>16 or nodes>64:raise Unsupported('expression bound')
        m=re.match(r'x\[(0|[1-9][0-9]*)\]',s[pos:])
        if m:
            n=int(m[1]);pos+=len(m[0])
            if n>=slots:raise Unsupported('slot range')
            return ('slot',n)
        m=re.match(r'(0|[1-9][0-9]*)u64',s[pos:])
        if m:
            n=int(m[1]);pos+=len(m[0])
            if n>MAX_U64:raise Unsupported('literal range')
            return ('lit',n)
        consume('(');left=expr(depth+1)
        m=re.match(r' as u(32|64)\)\.wrapping_add\(',s[pos:])
        if not m:raise Unsupported('unsupported operator or cast')
        width=int(m[1]);pos+=len(m[0]);right=expr(depth+1);consume(f' as u{width}) as u64')
        return ('add',width,left,right)
    ast=expr(0)
    if pos!=len(s):raise Unsupported('trailing syntax')
    return ast
def remap(node,versions):
    if node[0]=='slot':return ('v',versions[node[1]]) if node[1] in versions else ('input',node[1])
    if node[0]=='lit':return node
    return ('add',node[1],remap(node[2],versions),remap(node[3],versions))
def walk(node,c):
    c[node[0]]+=1
    if node[0]=='add':c[f'add{node[1]}']+=1;walk(node[2],c);walk(node[3],c)
def render(node):
    if node[0] in ('input','slot'):return f'x[{node[1]}]'
    if node[0]=='v':return f'v{node[1]}'
    if node[0]=='lit':return f'{node[1]}u64'
    w=node[1];return f'({render(node[2])} as u{w}).wrapping_add({render(node[3])} as u{w}) as u64'
def projection(assignments):
    versions={};defs=[];before=Counter()
    for dst,ast in assignments:
        walk(ast,before)
        defs.append(remap(ast,versions));versions[dst]=len(defs)-1
    live=set()
    def visit(n):
        if n[0]=='v':
            i=n[1]
            if i not in live:live.add(i);visit(defs[i])
        elif n[0]=='add':visit(n[2]);visit(n[3])
    for i in versions.values():visit(('v',i))
    after=Counter();lines=[]
    for i in sorted(live):
        walk(defs[i],after);lines.append(f'let v{i}={render(defs[i])};\n')
    for dst,i in sorted(versions.items()):lines.append(f'x[{dst}]=v{i};\n')
    text='{\n'+''.join(lines)+'}\n'
    return {'projected_bytes':len(text.encode()),'projection_sha256':hashlib.sha256(text.encode()).hexdigest(),
            'old_assignments':len(defs),'new_bindings':len(live),'new_writebacks':len(versions),
            'old_slot_reads':before['slot'],'new_slot_reads':after['input'],'new_version_refs':after['v'],
            'old_add_nodes':before['add'],'new_add_nodes':after['add'],'old_add32_nodes':before['add32'],'old_add64_nodes':before['add64'],'new_add32_nodes':after['add32'],'new_add64_nodes':after['add64'],
            'old_literals':before['lit'],'new_literals':after['lit'],'old_rhs_nodes':before['slot']+before['lit']+before['add'],'new_rhs_nodes':after['input']+after['v']+after['lit']+after['add'],'dead_versions':len(defs)-len(live),
            'simple_direct':all(a[0]!='add' or (a[2][0] in ('slot','lit') and a[3][0] in ('slot','lit')) for _,a in assignments)}
def region(raw,slots,ordinal):
    require(set(raw)=={'ordinal','ops','integer_provenance','gap','skipped_identity','statements','block','epoch','boundary'} and raw['ordinal']==ordinal,'region identity')
    require(all(integer(raw[k]) for k in ('ordinal','ops','skipped_identity','block','epoch')) and type(raw['gap']) is bool and type(raw['integer_provenance']) is bool and type(raw['statements']) is list and raw['boundary'] in ('external','operator_cap','unsupported','finish'),'region schema')
    statements=raw['statements'];old=0;last=None;gap=False;parsed=[];unsupported_kind=False;unsupported_expr=False
    for q in statements:
        require(set(q)=={'dst','kind','start','end','text'} and all(integer(q[k]) for k in ('dst','start','end')) and q['dst']<slots and q['kind'] in KINDS and type(q['text']) is str,'assignment schema')
        t=q['text'];prefix=f'x[{q["dst"]}]='
        require(q['end']>q['start'] and len(t.encode())==q['end']-q['start'] and t.startswith(prefix) and t.endswith(';\n'),'exact assignment bytes')
        if last is not None:
            require(q['start']>=last,'overlapping assignment spans')
            gap|=q['start']!=last
        last=q['end'];old+=len(t.encode())
        if q['kind'] not in ('slot','bits','term'):
            unsupported_kind=True;continue
        try:
            ast=parse_expr(t[len(prefix):-2],slots)
            if render(ast)!=t[len(prefix):-2] or ast[0]!={'slot':'slot','bits':'lit','term':'add'}[q['kind']]:raise Unsupported('shape or tag mismatch')
            parsed.append((q['dst'],ast))
        except Unsupported:unsupported_expr=True
    require(gap==raw['gap'],'gap counter mismatch')
    cause=next((why for why,cond in zip(REASONS,(not raw['integer_provenance'],gap,not statements,not 1<=raw['ops']<=16 or not 1<=len(statements)<=16,unsupported_kind,unsupported_expr)) if cond),None)
    res={'ordinal':ordinal,'block':raw['block'],'epoch':raw['epoch'],'boundary':raw['boundary'],'ops':raw['ops'],'assignments':len(statements),'old_bytes':old,'raw_statement_sha256':digest(statements),'skipped_identity':raw['skipped_identity'],'first_byte':statements[0]['start'] if statements else None,'end_byte':last,'reason':cause,'admitted':cause is None}
    if cause is None:
        require(len(parsed)==len(statements),'parsed count')
        res.update(projection(parsed));res['net_bytes']=res['projected_bytes']-old;res['admitted_old_bytes']=old
    else:res['net_bytes']=0
    return res
FIELDS=('ops','assignments','old_bytes','skipped_identity','net_bytes','projected_bytes','admitted_old_bytes','old_assignments','new_bindings','new_writebacks','old_slot_reads','new_slot_reads','new_version_refs','old_add_nodes','new_add_nodes','old_add32_nodes','old_add64_nodes','new_add32_nodes','new_add64_nodes','old_literals','new_literals','old_rhs_nodes','new_rhs_nodes','dead_versions')
def summarize(rows):
    c=Counter({k:0 for k in FIELDS});rejected=Counter({k:0 for k in REASONS});admitted=direct=0
    for x in rows:
        c.update({k:x.get(k,0) for k in FIELDS});c['boundary_'+x['boundary']]+=1
        if x['admitted']:admitted+=1;direct+=int(x['simple_direct'])
        else:rejected[x['reason']]+=1
    return {**c,'regions':len(rows),'admitted_regions':admitted,'direct_regions':direct,'rejected_regions':dict(rejected)}
def private_records(root,check_guard=None):
    require(root.is_dir() and not root.is_symlink(),'observer directory')
    h=load_json(root/'header.json')
    require(set(h)=={'imports','bodies','funcs','relaxed'} and all(integer(h[k]) for k in ('imports','bodies','funcs')) and h['relaxed'] is False and h['imports']+h['bodies']==h['funcs'] and h['funcs']<=1_000_000,'header range')
    expected={'header.json'}|{f'f{i}.json' for i in range(h['imports'],h['funcs'])}
    require({p.name for p in root.iterdir()}==expected,'missing or unknown body ordinal')
    bodies=[];counts=Counter();reasons=Counter({k:0 for k in REASONS})
    for i in range(h['imports'],h['funcs']):
        if check_guard is not None and i%32==0:check_guard()
        d=load_json(root/f'f{i}.json')
        require(type(d['id']) is int and d['id']==i and type(d['regions']) is list,'body identity')
        if d['status']=='validated_skipped':
            require(set(d)=={'id','status','regions'} and not d['regions'],'skipped record')
            bodies.append({'id':i,'status':d['status']});counts['validated_skipped']+=1
            continue
        require(d['status']=='lowered' and set(d)=={'id','status','slots','regions'} and integer(d['slots']),'lowered record')
        rr=[region(q,d['slots'],n) for n,q in enumerate(d['regions'])]
        require(all(a['epoch']<b['epoch'] and a['block']<=b['block'] for a,b in zip(rr,rr[1:])), 'region order')
        last_by_block={}
        for row in rr:
            if row['first_byte'] is not None:
                require(row['first_byte']>=last_by_block.get(row['block'],0),'overlap between regions in block')
                last_by_block[row['block']]=row['end_byte']
        totals=summarize(rr);counts.update({k:v for k,v in totals.items() if k!='rejected_regions'})
        reasons.update(totals['rejected_regions']);counts['lowered']+=1
        # Keep exact per-body canonical region digest and scoped numeric totals, not raw text.
        bodies.append({'id':i,'status':'lowered','slots':d['slots'],'region_sha256':digest(rr),'totals':totals})
    require(counts['lowered']+counts['validated_skipped']==h['bodies'],'body coverage')
    require(counts['admitted_regions']+sum(reasons.values())==counts['regions'],'region coverage')
    summary={'header':h,'totals':dict(counts),'rejected_regions':dict(reasons),'body_sha256':digest(bodies)}
    if check_guard is not None:check_guard()
    return summary,bodies
def tree(root):
    files=[];rust=0
    require(root.is_dir() and not root.is_symlink(),'output root')
    for p in sorted(root.rglob('*')):
        s=p.lstat()
        require(stat.S_ISREG(s.st_mode) or stat.S_ISDIR(s.st_mode),'unexpected tree entry')
        name=p.relative_to(root).as_posix();mode=stat.S_IMODE(s.st_mode)
        if p.is_dir():files.append((name,mode,'directory',0,''));continue
        with p.open('rb') as f:h=hashlib.file_digest(f,'sha256').hexdigest()
        files.append((name,mode,'file',s.st_size,h))
        if p.suffix=='.rs':rust+=s.st_size
    return {'tree_sha256':digest(files),'files':sum(x[2]=='file' for x in files),'bytes':sum(x[3] for x in files),'rust_bytes':rust}
