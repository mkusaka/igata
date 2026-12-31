"""Pure bounded diagnostic parser; never replaces the constructor oracle."""
import hashlib,json
CASE='constructors_match_the_official_worker'
PHASES=('fixtures','initial','linked','relocation','before_memory','constructors','after_memory','host_final')
# Original pinned lines; helper sites are shared across phases.
SITES={
 'parse_initial':(('fixtures',),50,'shape'),'parse_linked':(('fixtures',),51,'shape'),
 'parse_before':(('fixtures',),52,'shape'),'parse_after':(('fixtures',),53,'shape'),
 'binding_order':(('fixtures',),55,'shape'),'parse_slots':(('fixtures',),65,'count'),
 'parse_host':(('fixtures',),66,'shape'),'host_kind_count':(('fixtures',),67,'count'),
 'host_total_count':(('fixtures',),68,'count'),'instance_new':(('initial',),69,'shape'),
 'initial_host_empty':(('initial',),70,'count'),
 'bound_global':(('initial','linked','relocation','constructors'),32,'equality'),
 'bound_table':(('initial','linked','relocation','constructors'),40,'count'),
 'bound_memory':(('initial','linked','relocation','constructors'),42,'count'),
 'globals_count':(('initial','linked','relocation','constructors'),45,'count'),
 'table_delta':(('linked',),85,'shape'),'table_grow':(('linked',),86,'count'),
 'linked_memory_size':(('linked',),88,'count'),'linked_globals_count':(('linked',),91,'count'),
 'slot_preexisting_null':(('linked',),93,'equality'),'slot_install':(('linked',),98,'shape'),
 'relocation_call':(('relocation',),106,'shape'),'relocation_host_empty':(('relocation',),107,'count'),
 'read_before':(('before_memory',),109,'shape'),'read_after':(('before_memory',),110,'shape'),
 'before_memory_len':(('before_memory',),111,'size'),'after_fixture_len':(('before_memory',),112,'size'),
 'memory_len':(('before_memory','after_memory'),18,'size'),
 'memory_bytes_equal':(('before_memory','after_memory'),20,'equality'),
 'constructors_call':(('constructors',),115,'shape'),'host_counts_equal':(('host_final',),118,'equality'),
 'registered_types_nonzero':(('host_final',),119,'count'),
}
def require(c):
    if not c:raise ValueError('invalid staged diagnostic')
def no_duplicates(pairs):
    d={}
    for k,v in pairs:
        require(k not in d);d[k]=v
    return d
def bounded_count(v):return type(v) is int and 0<=v<=2**32
def observation(kind,x):
    require(type(x) is dict and x.get('kind')==kind)
    if kind in ('count','size'):
        require(set(x)=={'kind','actual','expected'} and bounded_count(x['actual']) and bounded_count(x['expected']))
    elif kind=='equality':
        require(set(x)=={'kind','equal'} and type(x['equal']) is bool)
    else:
        require(kind=='shape' and set(x)=={'kind','actual','expected'} and x['actual'] in ('ok','trap','invalid','missing','not_observed') and x['expected'] in ('ok','trap','invalid','missing','not_observed'))
def parse(raw):
    require(type(raw) is bytes and len(raw)<=4096)
    records=[json.loads(line,object_pairs_hook=no_duplicates) for line in raw.decode('utf-8','strict').splitlines()]
    completed=[];failure=None
    for item in records:
        require(type(item) is dict and item.get('case')==CASE and failure is None)
        event=item.get('event')
        if event=='phase_ok':
            require(set(item)=={'case','event','phase'} and len(completed)<len(PHASES) and item['phase']==PHASES[len(completed)])
            completed.append(item['phase'])
        else:
            require(event=='assertion_failure' and set(item)=={'case','event','phase','site','line','ordinal','observation'} and len(completed)<len(PHASES))
            require(item['phase']==PHASES[len(completed)] and item['site'] in SITES)
            allowed,line,kind=SITES[item['site']]
            require(item['phase'] in allowed and type(item['line']) is int and item['line']==line and bounded_count(item['ordinal']))
            observation(kind,item['observation']);failure=item
    return {'completed_phases':completed,'first_open_site':failure,'diagnostic_complete':completed==list(PHASES) and failure is None,'diagnostic_raw_sha256':hashlib.sha256(raw).hexdigest()}
def combine(original_observer,raw):
    # The independently supplied original oracle is mandatory.
    d=parse(raw);facts=original_observer['facts'];o=original_observer['oracle']
    original=(original_observer['profile']=='official' and original_observer['accepted'] is True and facts['oracle_verified'] is True and facts['child_exit']==0 and facts['wrapper_exit']==0 and facts['guard']=='none' and o['exact_case_summary'] is True)
    d['accepted']=original and d['diagnostic_complete']
    d['failure_site_observed']=d['first_open_site'] is not None and facts['child_exit']==101 and facts['guard']=='none' and not original
    return d
