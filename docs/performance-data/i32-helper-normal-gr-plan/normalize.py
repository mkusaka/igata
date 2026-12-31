#!/usr/bin/env python3
"""Prototype only: exact nonsharded structural i32.add source correspondence."""
import argparse,hashlib,json,re
from pathlib import Path
NAME=b'wasm_i32_add'
# This exact proposed block binds the executable implementation, not any
# semantically unspecified replacement. Actual source approval is separate.
HELPER=b'\n#[doc(hidden)]\n#[inline(always)]\npub fn wasm_i32_add(a: u64, b: u64) -> u64 {\n    (a as u32).wrapping_add(b as u32) as u64\n}\n'
IDENT=re.compile(rb'[A-Za-z_\x80-\xff][A-Za-z0-9_\x80-\xff]*')
RAW=re.compile(rb'(?:br|cr|r)(#{0,255})"')
PURE_NAMES={b'x',b'if',b'else',b'as',b'u32',b'u64',b'i8',b'i16',b'i32',b'i64',NAME,b'wrapping_add',b'wrapping_sub',b'wrapping_mul',b'wrapping_div',b'wrapping_rem',b'wrapping_shl',b'wrapping_shr',b'rotate_left',b'rotate_right',b'leading_zeros',b'trailing_zeros',b'count_ones'}
PART=re.compile(r'src/part[0-9]+\.rs\Z')
INCLUDE=re.compile(rb'^include!\("(part[0-9]+\.rs)"\);\n',re.M)
def require(condition,message):
    if not condition:raise ValueError(message)
def sha(x):return hashlib.sha256(x).hexdigest()
def quoted(data,i,quote):
    require(data[i]==quote,'literal start')
    j=i+1
    while j<len(data):
        if data[j]==92:j+=2
        elif data[j]==quote:return j+1
        else:j+=1
    raise ValueError('unterminated quoted literal')
def apostrophe(data,i):
    require(data[i]==39,'apostrophe start')
    j=i+1
    require(j<len(data),'unterminated apostrophe')
    if data[j]==92:return quoted(data,i,39)
    # A single UTF-8 scalar followed by apostrophe is a character literal.
    b=data[j];n=1 if b<128 else (2 if 0xc2<=b<=0xdf else (3 if 0xe0<=b<=0xef else (4 if 0xf0<=b<=0xf4 else 0)))
    if n and j+n<len(data) and data[j+n]==39:
        data[j:j+n].decode('utf-8');return j+n+1
    m=IDENT.match(data,j)
    require(m is not None,'unsupported apostrophe token')
    require(m.end()==len(data) or data[m.end()]!=39,'unsupported multi-character literal')
    return m.end() # lifetime or label
def noncode(data,i):
    c=data[i]
    if c==47:
        if data.startswith(b'//',i):
            end=data.find(b'\n',i+2);return end+1 if end!=-1 else len(data)
        if data.startswith(b'/*',i):
            depth=1;j=i+2
            while j<len(data) and depth:
                if data.startswith(b'/*',j):depth+=1;j+=2
                elif data.startswith(b'*/',j):depth-=1;j+=2
                else:j+=1
            require(depth==0,'unterminated block comment');return j
    if c==34:return quoted(data,i,34)
    if c==39:return apostrophe(data,i)
    if c in (98,99,114):
        m=RAW.match(data,i)
        if m:
            finish=b'"'+m[1];j=data.find(finish,m.end());require(j!=-1,'unterminated raw literal');return j+len(finish)
        if data.startswith((b'b"',b'c"'),i):return quoted(data,i+1,34)
        if data.startswith(b"b'",i):
            end=apostrophe(data,i+1);require(data[end-1]==39,'invalid byte char');return end
    return None
def args(data,opening):
    require(data[opening]==40,'helper call must be unqualified exact two-argument syntax')
    stack=[40];commas=[];i=opening+1
    matches={41:40,93:91,125:123}
    while i<len(data):
        literal=noncode(data,i)
        require(literal is None,'non-pure literal/comment/lifetime in helper operand')
        ident=IDENT.match(data,i)
        if ident:
            require(ident[0] in PURE_NAMES,'unknown identifier in pure helper operand');i=ident.end();continue
        b=data[i]
        require(b not in (58,59,63),'unsupported qualifier, statement or fallible expression in helper operand')
        require(b!=61 or data[max(opening+1,i-1):i] in (b'=',b'!',b'<',b'>') or data[i:i+2]==b'==','assignment in helper operand')
        if b in (40,91,123):
            stack.append(b);require(len(stack)<=256,'argument nesting unsupported')
        elif b in matches:
            require(stack and stack[-1]==matches[b],'unbalanced helper argument delimiter')
            stack.pop()
            if not stack:
                require(len(commas)==1,'helper must have exactly two arguments')
                left,right=data[opening+1:commas[0]],data[commas[0]+1:i]
                require(left.strip() and right.strip(),'empty helper argument')
                return left,right,i+1
        elif b==44 and len(stack)==1:commas.append(i)
        i+=1
    raise ValueError('unterminated helper call')
def normalize(data,allow=True,depth=0):
    require(depth<=64,'helper nesting unsupported')
    i=0;start=0;out=[];count=0
    while i<len(data):
        skipped=noncode(data,i)
        if skipped is not None:i=skipped;continue
        # Raw identifier is not the exact emitted helper syntax.
        if data.startswith(b'r#'+NAME,i):
            end=i+2+len(NAME);m=IDENT.match(data,i+2)
            require(m is None or m.end()!=end,'raw helper identifier unsupported')
        m=IDENT.match(data,i)
        if m:
            if m[0]!=NAME:i=m.end();continue
            require(allow,'reference contains unexpected helper')
            require(m.end()<len(data) and data[m.end()]==40,'unexpected non-call helper identifier')
            require(data[max(0,i-2):i]!=b'::' and data[max(0,i-1):i]!=b'.','qualified helper call unsupported')
            left,right,end=args(data,m.end())
            a,c=normalize(left,True,depth+1);b,d=normalize(right,True,depth+1)
            out.append(data[start:i]);out.append(b'('+a+b' as u32).wrapping_add('+b+b' as u32) as u64')
            count+=1+c+d;start=i=end
        else:i+=1
    out.append(data[start:]);return b''.join(out),count
def read_tree(root):
    require(root.is_dir() and not root.is_symlink(),'unsafe root')
    result={}
    for p in sorted(root.rglob('*')):
        require(not p.is_symlink(),'symlink in output')
        if p.is_file():result[p.relative_to(root).as_posix()]=p.read_bytes()
        else:require(p.is_dir(),'special output file')
    require('src/lib.rs' in result and 'src/runtime.rs' in result,'missing expected unsharded files')
    require(not any(re.match(r'src/group[0-9]+\.rs\Z',n) or n.startswith('src/support/') for n in result),'sharded layout unsupported')
    return result
def flatten(files):
    root=files['src/lib.rs'];parts={n for n in files if PART.fullmatch(n)}
    require(all(PART.fullmatch(n) for n in files if n.startswith('src/part') and n.endswith('.rs')),'unsupported part filename')
    seen=set()
    def include(m):
        n='src/'+m[1].decode('ascii')
        require(n in parts and n not in seen,'missing or duplicate part inclusion')
        seen.add(n);data=files[n];require(data and data.endswith(b'\n'),'part newline boundary unsupported')
        return data
    flat=INCLUDE.sub(include,root)
    require(parts==seen,'unreferenced part file or unfamiliar include')
    require(re.search(rb'include!\s*\(\s*"part',flat) is None,'residual or unfamiliar part include')
    return flat,parts
def compare(reference,candidate):
    old=read_tree(reference);new=read_tree(candidate)
    old_flat,old_parts=flatten(old);new_flat,new_parts=flatten(new)
    require(set(old)-old_parts==set(new)-new_parts,'unrelated output path difference')
    require(old['src/runtime.rs'].count(HELPER)==0 and new['src/runtime.rs'].count(HELPER)==1,'expected exact unique helper body')
    require(new['src/runtime.rs'].replace(HELPER,b'',1)==old['src/runtime.rs'],'unrelated runtime difference')
    for n in sorted(set(old)-old_parts-{'src/lib.rs','src/runtime.rs'}):
        require(old[n]==new[n],'unrelated generated content difference')
    old_norm,old_count=normalize(old_flat,False)
    norm,count=normalize(new_flat,True)
    require(old_count==0 and old_flat==old_norm,'unexpected reference normalization')
    require(norm==old_flat,'normalized emitted Rust differs')
    return {'normalized_flat_sha256':sha(norm),'reference_flat_sha256':sha(old_flat),'actual_candidate_flat_sha256':sha(new_flat),'expanded_helper_calls':count,'reference_parts':len(old_parts),'candidate_parts':len(new_parts),'reference_rust_bytes':sum(len(b) for n,b in old.items() if n.endswith('.rs')),'candidate_rust_bytes':sum(len(b) for n,b in new.items() if n.endswith('.rs')),'other_files_exact':True,'runtime_exact_after_helper_removal':True,'unsharded_only':True,'prototype_only':True}
def main():
    p=argparse.ArgumentParser();p.add_argument('reference',type=Path);p.add_argument('candidate',type=Path);a=p.parse_args()
    print(json.dumps(compare(a.reference,a.candidate),sort_keys=True))
if __name__=='__main__':main()
