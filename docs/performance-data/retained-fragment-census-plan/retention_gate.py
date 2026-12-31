#!/usr/bin/env python3
"""Strict numeric old Lowered retention checkpoint observer; not RSS or time."""
import hashlib,json,stat
from pathlib import Path

def require(ok,message):
    if not ok:raise ValueError(message)
def integer(x):return type(x) is int and x>=0
def canonical(x):return json.dumps(x,sort_keys=True,separators=(',',':'),ensure_ascii=True).encode()
def digest(x):return hashlib.sha256(canonical(x)).hexdigest()
def load_json(path):
    require(path.is_file() and not path.is_symlink() and path.stat().st_size<=64*1024**2,'private record bound')
    def pairs(items):
        d={}
        for k,v in items:
            require(k not in d,'duplicate JSON key');d[k]=v
        return d
    return json.loads(path.read_text(),object_pairs_hook=pairs)
def ints(d,ks):return all(integer(d[k]) for k in ks)
def string_stat(t):
    require(type(t) is dict and set(t)=={'len','cap'} and ints(t,('len','cap')) and t['len']<=t['cap'],'string capacity')
    return t['len'],t['cap']
def plan_row(p,h):
    keys={'ordinals','encoded_sizes','jobs','workers','encoded_bytes','encoded_budget','groups','attempted_or_sorted_results','error_ordinals','success','joined_result_vec_capacity','joined_result_item_bytes','joined_result_descriptor_bytes'}
    require(set(p)==keys and type(p['success']) is bool and ints(p,('jobs','workers','encoded_bytes','encoded_budget','joined_result_vec_capacity','joined_result_item_bytes','joined_result_descriptor_bytes')),'plan schema')
    ids=p['ordinals'];sizes=p['encoded_sizes'];a=p['attempted_or_sorted_results'];e=p['error_ordinals'];g=p['groups'];n=len(ids)
    require(n>0 and all(map(integer,ids+sizes+a+e)) and len(sizes)==n and ids==list(range(ids[0],ids[0]+n)),'contiguous body ordinals')
    require(p['jobs']==h['jobs'] and 1<=p['jobs']<=64 and n<=p['jobs']*32 and sum(sizes)==p['encoded_bytes'],'encoded body total')
    require(p['encoded_budget']==min(p['jobs'],8)*256*1024 and (n==1 or sum(sizes)<=p['encoded_budget']),'encoded batch budget')
    require(p['workers']==min(p['jobs'],(sum(sizes)+4095)//4096,n),'old worker policy')
    require(p['success']==(not e),'actual outcome')
    if p['workers']<2:
        require(g==[] and p['joined_result_vec_capacity']==p['joined_result_item_bytes']==p['joined_result_descriptor_bytes']==0,'serial no joined vector')
        require(a==ids[:len(a)] and (a==ids if not e else len(e)==1 and a and e[0]==a[-1]),'serial exact attempted first-error prefix')
    else:
        require(len(g)==p['workers'] and all(type(x) is list and x and all(map(integer,x)) for x in g),'parallel groups')
        require(sorted(i for group in g for i in group)==list(range(n)),'parallel groups complete uniquely')
        require(a==ids and e==sorted(set(e)) and all(x in ids for x in e),'parallel attempts all sorted errors')
        require(p['joined_result_vec_capacity']>=n and p['joined_result_item_bytes']>0 and p['joined_result_descriptor_bytes']==p['joined_result_vec_capacity']*p['joined_result_item_bytes'],'joined result descriptor bytes')
    return ids
def body_row(b,ordinal):
    require(set(b)=={'ordinal','slots','function','shared_leaf','groups','group_vec_capacity','string_descriptor_size','group_descriptor_bytes','payload_len','payload_cap'} and b['ordinal']==ordinal and ints(b,('ordinal','slots','group_vec_capacity','string_descriptor_size','group_descriptor_bytes','payload_len','payload_cap')),'lowered body schema')
    require(type(b['groups']) is list and b['group_vec_capacity']>=len(b['groups']) and b['string_descriptor_size']>0,'group descriptor capacity')
    pairs=[string_stat(b['function'])]+([string_stat(b['shared_leaf'])] if b['shared_leaf'] is not None else [])+[string_stat(x) for x in b['groups']]
    require(b['payload_len']==sum(x[0] for x in pairs) and b['payload_cap']==sum(x[1] for x in pairs) and b['group_descriptor_bytes']==b['group_vec_capacity']*b['string_descriptor_size'],'exact payload and descriptors')
    return b['payload_len'],b['payload_cap'],b['group_descriptor_bytes']
def point_row(x,i,rows,remaining_cap,remaining_desc,output_desc):
    keys={'consumed','remaining_payload_cap','remaining_group_descriptor_bytes','output_descriptor_bytes','root','support','dispatchers','source_parts','tracked_inventory_lower','consuming_body_payload_upper','consuming_body_descriptor_upper','tracked_inventory_upper'}
    require(set(x)==keys and ints(x,('consumed','remaining_payload_cap','remaining_group_descriptor_bytes','output_descriptor_bytes','tracked_inventory_lower','consuming_body_payload_upper','consuming_body_descriptor_upper','tracked_inventory_upper')),'checkpoint schema')
    require(x['consumed']==i and x['remaining_payload_cap']==remaining_cap and x['remaining_group_descriptor_bytes']==remaining_desc and x['output_descriptor_bytes']==output_desc,'exact consume suffix')
    strings=[string_stat(x[k]) for k in ('root','support','dispatchers')]
    parts=x['source_parts'];require(type(parts) is list and len(parts)==2,'two source part buffers')
    for p in parts:
        require(set(p)=={'present','staged_len','writer_cap'} and type(p['present']) is bool and ints(p,('staged_len','writer_cap')) and (p['present'] or p['staged_len']==p['writer_cap']==0),'part disk/buffer schema')
    lower=remaining_cap+remaining_desc+output_desc+sum(v[1] for v in strings)+sum(p['writer_cap'] for p in parts)
    old=rows[i-1] if i else (0,0,0)
    require(x['tracked_inventory_lower']==lower and x['consuming_body_payload_upper']==old[1] and x['consuming_body_descriptor_upper']==old[2] and x['tracked_inventory_upper']==lower+old[1]+old[2],'accounted inventory bounds')
    return {'root_len':strings[0][0],'root_cap':strings[0][1],'support_len':strings[1][0],'support_cap':strings[1][1],
            'dispatcher_len':strings[2][0],'dispatcher_cap':strings[2][1],
            'part_writer_cap':sum(p['writer_cap'] for p in parts),'part_staged_len':sum(p['staged_len'] for p in parts),
            'tracked_lower':lower,'tracked_upper':x['tracked_inventory_upper']}
def completed_row(r,plan,ids):
    keys={'first','body_count','output_vec_capacity','lowered_descriptor_size','output_descriptor_bytes','bodies','points'}
    require(set(r)==keys and ints(r,('first','body_count','output_vec_capacity','lowered_descriptor_size','output_descriptor_bytes')) and r['first']==ids[0] and r['body_count']==len(ids),'completed batch schema')
    require(r['output_vec_capacity']>=len(ids) and r['lowered_descriptor_size']>0 and r['output_descriptor_bytes']==r['output_vec_capacity']*r['lowered_descriptor_size'],'output vector descriptors')
    require(type(r['bodies']) is list and len(r['bodies'])==len(ids) and type(r['points']) is list and len(r['points'])==len(ids)+1,'complete body and checkpoints')
    rows=[body_row(b,i) for b,i in zip(r['bodies'],ids)]
    remaining_cap=sum(x[1] for x in rows);remaining_desc=sum(x[2] for x in rows);total=remaining_cap
    points=[]
    for i,x in enumerate(r['points']):
        if i:remaining_cap-=rows[i-1][1];remaining_desc-=rows[i-1][2]
        points.append(point_row(x,i,rows,remaining_cap,remaining_desc,r['output_descriptor_bytes']))
    require(remaining_cap==remaining_desc==0,'exact final residual zero')
    maxsingle=max(x[1] for x in rows)
    return {'first':ids[0],'last':ids[-1],'bodies':len(ids),'workers':plan['workers'],'encoded_bytes':plan['encoded_bytes'],
            'payload_len_total':sum(x[0] for x in rows),'payload_cap_total':total,'slack_total':sum(x[1]-x[0] for x in rows),
            'max_single_payload_cap':maxsingle,'max_single_payload_len':max(x[0] for x in rows),
            'group_descriptor_total':sum(x[2] for x in rows),'output_descriptor_bytes':r['output_descriptor_bytes'],
            'joined_descriptor_bytes':plan['joined_result_descriptor_bytes'],
            'completed_payload_minus_max_single':total-maxsingle,
            **{'max_'+k:max(p[k] for p in points) for k in points[0]},
            'plan_digest':digest(plan),'completed_digest':digest(r),'body_digest':digest(r['bodies']),'checkpoint_digest':digest(r['points'])}
def header_row(root,policy):
    h=load_json(root/'header.json')
    require(set(h)=={'imports','bodies','funcs','jobs','shards','split','guided','relaxed'} and ints(h,('imports','bodies','funcs','jobs','shards','split')) and h['imports']+h['bodies']==h['funcs'] and h['funcs']<=1000000 and 1<=h['jobs']<=64 and type(h['guided']) is bool and h['relaxed'] is False,'strict header')
    if policy!='auto':require(h['jobs']==int(policy),'explicit worker policy')
    return h
def valid_records(root,policy,check=None):
    h=header_row(root,policy);allnames={p.name for p in root.iterdir()};plans={}
    for name in allnames:
        if name.startswith('plan-') and name.endswith('.json'):
            p=load_json(root/name);ids=plan_row(p,h)
            require(name==f'plan-{ids[0]}.json' and ids[0] not in plans and p['success'],'successful exact plan identity')
            plans[ids[0]]=(p,ids)
    require(set(allnames)=={'header.json'}|{f'plan-{i}.json' for i in plans}|{f'completed-{i}.json' for i in plans},'all expected files only')
    require([i for k in sorted(plans) for i in plans[k][1]]==list(range(h['imports'],h['funcs'])),'complete body coverage')
    batch=[]
    for i in sorted(plans):
        if check is not None:check()
        p,ids=plans[i];batch.append(completed_row(load_json(root/f'completed-{i}.json'),p,ids))
    require(batch,'at least one successful body batch')
    totals=summarize_batches(batch)
    return {'header':h,'totals':totals,'batch_digest':digest(batch)},batch
def summarize_batches(batch):
    require(bool(batch),'nonempty numeric batch summary')
    totals={k:sum(x[k] for x in batch) for k in ('bodies','encoded_bytes','payload_len_total','payload_cap_total','slack_total')}
    peakkeys=('payload_cap_total','max_single_payload_cap','max_single_payload_len','group_descriptor_total','output_descriptor_bytes','joined_descriptor_bytes','completed_payload_minus_max_single','max_root_len','max_root_cap','max_support_len','max_support_cap','max_dispatcher_len','max_dispatcher_cap','max_part_writer_cap','max_part_staged_len','max_tracked_lower','max_tracked_upper')
    totals.update({'peak_'+k:max(x[k] for x in batch) for k in peakkeys});totals.update(batches=len(batch),serial_batches=sum(x['workers']<2 for x in batch),parallel_batches=sum(x['workers']>=2 for x in batch))
    return totals
def invalid_records(root,policy):
    h=header_row(root,policy)
    require(h['imports']==0 and h['bodies']==2 and {p.name for p in root.iterdir()}=={'header.json','plan-0.json'},'invalid batch exact scope')
    p=load_json(root/'plan-0.json');ids=plan_row(p,h)
    require(ids==[0,1] and not p['success'],'invalid both reachable body plan')
    if policy=='1':require(p['workers']==1 and p['attempted_or_sorted_results']==[0] and p['error_ordinals']==[0],'serial first error only')
    elif policy=='4':require(p['workers']>=2 and p['attempted_or_sorted_results']==[0,1] and p['error_ordinals']==[0,1],'parallel complete errors first ordinal')
    else:raise ValueError('unexpected error policy')
    return {'header':h,'attempted':p['attempted_or_sorted_results'],'errors':p['error_ordinals'],'workers':p['workers'],'plan_digest':digest(p)}
def tree(root):
    files=[];rust=0
    require(root.is_dir() and not root.is_symlink(),'tree root')
    for p in sorted(root.rglob('*')):
        s=p.lstat();require(stat.S_ISREG(s.st_mode) or stat.S_ISDIR(s.st_mode),'unexpected tree entry')
        name=p.relative_to(root).as_posix();mode=stat.S_IMODE(s.st_mode)
        if p.is_dir():files.append((name,mode,'directory',0,''));continue
        with p.open('rb') as f:h=hashlib.file_digest(f,'sha256').hexdigest()
        files.append((name,mode,'file',s.st_size,h))
        if p.suffix=='.rs':rust+=s.st_size
    return {'tree_sha256':digest(files),'files':sum(x[2]=='file' for x in files),'bytes':sum(x[3] for x in files),'rust_bytes':rust}
