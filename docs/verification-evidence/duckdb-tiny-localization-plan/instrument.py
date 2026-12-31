#!/usr/bin/env python3
"""Insert only test-side diagnostics. Erasure must recover exact plain bytes."""
import hashlib,re
from pathlib import Path
INSERT=' // IGATA_DIAG_INSERT'
SITES=('table_grow','slot_null','relocation_word','host_count')
MARK=re.compile(r'^    // OBSERVE ([a-z_]+) (count|equal) ([a-z_]+) ([a-z_]+)$')
def require(c,msg):
    if not c:raise ValueError(msg)
def sha(b):return hashlib.sha256(b).hexdigest()
HELPER=r'''
fn emit_stage(case: Case, site: &str, event: &str, line: u32, equal: bool, actual: Option<u64>, expected: Option<u64>) {
    let value = |n:Option<u64>| n.map(|n| n.to_string()).unwrap_or_else(|| "null".into());
    eprintln!("IGATA_DUCKDB_TINY_SITE {{\"case\":\"{}\",\"site\":\"{}\",\"event\":\"{}\",\"line\":{},\"equal\":{},\"count_actual\":{},\"count_expected\":{}}}",
        case.name(), site, event, line, equal, value(actual), value(expected));
}
'''
def render(source,expected_sha):
    require(sha(source)==expected_sha,'plain source identity')
    text=source.decode('utf-8','strict');require(INSERT not in text,'unexpected insertion marker')
    lines=text.splitlines(keepends=True);out=[];sites={};i=0
    while i<len(lines):
        current=lines[i];out.append(current)
        match=MARK.fullmatch(current.rstrip('\n'))
        if not match:i+=1;continue
        site,kind,a,b=match.groups();require(site not in sites and len(out)<10000 and i+1<len(lines),'site inventory')
        required=f'    assert_eq!({a}, {b}, "tiny_{site}");\n'
        require(lines[i+1]==required,'original assertion identity')
        values=f'Some({a} as u64), Some({b} as u64)' if kind=='count' else 'None, None'
        out.append(f'    let stage_line = line!()+2;{INSERT}\n')
        out.append(f'    emit_stage(case, "{site}", "enter", stage_line, {a}=={b}, {values});{INSERT}\n')
        sites[site]={'line':len(out)+1,'kind':kind}
        out.append(lines[i+1])
        out.append(f'    emit_stage(case, "{site}", "ok", stage_line, {a}=={b}, {values});{INSERT}\n')
        i+=2
    require(tuple(sites)==SITES,'exact four site order')
    out.extend(x+INSERT+'\n' for x in HELPER.strip('\n').splitlines())
    generated=''.join(out).encode()
    require(erase(generated)==source,'instrumentation erasure differs from original')
    return generated,sites
def erase(generated):
    return b''.join(line for line in generated.splitlines(keepends=True) if not line.rstrip(b'\n').endswith(INSERT.encode()))
