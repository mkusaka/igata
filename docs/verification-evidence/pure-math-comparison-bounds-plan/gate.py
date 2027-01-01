#!/usr/bin/env python3
"""Exact pure-math result gate. Unknown/malformed output is not evidence."""
import hashlib,json,re
from pathlib import Path
HEX=re.compile(r'[0-9a-f]{64}')
def sha(b):return hashlib.sha256(b).hexdigest()
def require(ok,reason):
    if not ok:raise ValueError(reason)
def name_spans(text):
    # Independently derive the declaration and first ensures token from exact sources.
    lines=text.splitlines();rows=[]
    decl=re.compile(r'^proof fn ([a-zA-Z_]\w*)\s*\(')
    for i,line in enumerate(lines):
        m=decl.match(line)
        if m:
            j=i+1
            while j<len(lines) and not lines[j].lstrip().startswith('ensures '):
                require(not decl.match(lines[j]),'missing_ensures')
                j+=1
            require(j<len(lines),'missing_ensures')
            rows.append({'function':m[1],'line':j+1,'column':len(lines[j])-len(lines[j].lstrip())+len('ensures ')+1})
    return rows
def notes_allowed(blocks,anchors):
    # Entire pinned inherited diagnostic template only, timing digits are variable.
    def canonical(b):
        return re.sub(r'(?m)^(note: function body check (?:has been running for|finished in)) \d+ seconds?$',r'\1 N seconds',b.strip())
    def key(b):
        c=canonical(b)
        if c.startswith('note: function body check '):
            loc=re.search(r'(?m)^\s*--> wasm_semantics\.rs:(\d+):(\d+)\s*$',c)
            src=re.search(r'(?m)^\s*(\d+) \| (.+)$',c)
            require(loc is not None and src is not None and loc[1]==src[1] and len(re.findall(r'(?m)^\s*--> ',c))==1,'timing_location')
            lines=c.splitlines()
            require(all(re.fullmatch(r'\s*(?:\d+\s*\|.*|\|\s*\^*\s*|-->.*|reporting errors as they are discovered \(they may not be in source order\))?',line) for line in lines[1:]),'unknown_timing_body')
            return (lines[0],loc[1],loc[2],src[2])
        return c
    allowed={key(b) for b in anchors}
    seen=[key(b) for b in blocks]
    require(len(set(seen))==len(seen) and set(seen)<=allowed,'unknown_or_duplicate_note')
    start=any(isinstance(b,tuple) and 'has been running for' in b[0] for b in seen)
    finished=any(isinstance(b,tuple) and 'finished in' in b[0] for b in seen)
    require(start==finished,'unpaired_timing')
    triggers={b for b in allowed if isinstance(b,str) and ('automatically chose triggers' in b or 'trigger 1 of 1:' in b or 'Verus printed one or more' in b)}
    observed=set(seen)&triggers
    require(not observed or observed==triggers,'incomplete_inherited_notes')
def check_public(raw):
    # Original unredacted only; unsafe text is never copied to receipts.
    t=raw.decode('utf-8','strict')
    require(not re.search(r'(?i)(?:https?://|file://|(?<!\w)[a-z]:[\\/]|\\\\|(?<![A-Za-z0-9_./])/[A-Za-z_.~-][^\s]*|bearer\s|(?:api[_-]?key|secret|token|password)\s*[:=])',t),'unpublishable_raw')
    require(all(c in '\n\r\t' or 32 <= ord(c) < 127 for c in t),'non_ascii_or_control')
    return t
def parse(case,mode,exit_code,raw,negative_text,pos_verified=None):
    require(mode in ('positive','negative'),'mode')
    t=check_public(raw)
    require(not re.search(r'(?mi)^\s*(warning:|note: recommendation not met:)|rlimit',t),'warning_limit_or_recommendation')
    require(sha(negative_text.encode())==case['negative_sha256'],'negative_source_hash')
    require(name_spans(negative_text)==case['negative_expected'],'negative_source_names_and_spans')
    rows=re.findall(r'(?m)^verification results:: (\d+) verified, (\d+) errors$',t)
    require(len(rows)==1,'summary_cardinality')
    verified,errors=map(int,rows[0]);expected=case['positive_exact'];minimum=case['positive_minimum']
    require(verified>=minimum and (expected is None or verified==expected),'obligation_count')
    neg=mode=='negative';n=len(case['negative_expected'])
    require(exit_code==(1 if neg else 0) and errors==(n if neg else 0),'exit_error_count')
    if neg:require(verified==pos_verified,'cross_count')
    trailer=f'verification results:: {verified} verified, {errors} errors'
    if neg:trailer+=f'\nerror: aborting due to {n} previous errors'
    require(t.rstrip().endswith(trailer),'terminal_footer')
    body=t.rstrip()[:-len(trailer)].strip()
    blocks=re.split(r'(?m)(?=^(?:note:|error:|warning:))',body) if body else []
    errors_seen=[];noteblocks=[]
    for block in blocks:
        if not block.strip():continue
        lines=block.splitlines();head=lines[0]
        if head.startswith('note:'):noteblocks.append(block);continue
        require(neg and head=='error: postcondition not satisfied','unrelated_diagnostic')
        locations=re.findall(r'(?m)^\s*--> ([A-Za-z0-9_]+\.rs):(\d+):(\d+)\s*$',block)
        require(len(locations)==1,'primary_location')
        file,line,col=locations[0];line=int(line);col=int(col)
        require(file==case['negative_name'],'wrong_file')
        expected_rows=[x for x in case['negative_expected'] if (x['line'],x['column'])==(line,col)]
        require(len(expected_rows)==1,'wrong_source_span')
        row=expected_rows[0];fn=row['function']
        require('failed this postcondition' in block and 'at the end of the function body' in block,'wrong_postcondition_or_function')
        # Some verifier diagnostics print the final statement rather than the function
        # declaration. Exact hashed source + primary line identifies the function.
        excerpts=re.findall(r'(?m)^\s*'+str(line)+r'\s*\|\s*(.*?)\s*$',block)
        actual=negative_text.splitlines()[line-1].strip()
        require(len(excerpts)==1 and (excerpts[0]==actual or (excerpts[0].endswith('...') and len(excerpts[0])>=30 and actual.startswith(excerpts[0][:-3]))),'wrong_source_excerpt')
        printed=re.findall(r'(?m)^\s*\d+\s*\|\s*proof fn ([a-zA-Z_]\w*)\s*\(',block)
        require(not printed or printed==[fn],'wrong_printed_function')
        require(all(re.fullmatch(r'\s*(?:\d+\s*\|.*|\|.*|-->.*|\.\.\.)?',x) for x in lines[1:] if x.strip()),'unknown_diagnostic_line')
        errors_seen.append(fn)
    notes_allowed(noteblocks,case['known_note_templates'])
    expect=sorted(x['function'] for x in case['negative_expected']) if neg else []
    require(sorted(errors_seen)==expect,'missing_duplicate_negative')
    return {'verified':verified,'errors':errors,'exit':exit_code,'intended':expect,'note_count':len(noteblocks),'raw_bytes':len(raw),'raw_sha256':sha(raw)}
def complete(cases,accepted):
    return list(accepted)==[x['id'] for x in cases] and all(v is True for v in accepted.values())
