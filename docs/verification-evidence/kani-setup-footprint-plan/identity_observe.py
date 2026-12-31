"""Strict allowlisted setup identity observations before acceptance, no secret paths."""
import re,subprocess
KNOWN_COMPONENTS={'cargo-x86_64-unknown-linux-gnu','rustc-x86_64-unknown-linux-gnu','rust-std-x86_64-unknown-linux-gnu','rust-docs-x86_64-unknown-linux-gnu','rustfmt-x86_64-unknown-linux-gnu','clippy-x86_64-unknown-linux-gnu','rust-src','rust-src-x86_64-unknown-linux-gnu','rustc-dev-x86_64-unknown-linux-gnu','llvm-tools-x86_64-unknown-linux-gnu','llvm-tools-preview-x86_64-unknown-linux-gnu'}
EXPECTED_COMPONENTS=sorted({'cargo-x86_64-unknown-linux-gnu','rustc-x86_64-unknown-linux-gnu','rust-std-x86_64-unknown-linux-gnu'})
VERSION=re.compile(r'^(rustc|cargo) [0-9]+\.[0-9]+\.[0-9]+(?:-[a-z0-9.\-]+)? \([a-f0-9]{7,64} \d{4}-\d{2}-\d{2}\)$')
KPAT=re.compile(r'^Kani Rust Verifier [0-9]+\.[0-9]+\.[0-9]+ \(standalone\)\nCBMC [0-9]+\.[0-9]+\.[0-9]+$')

def parse(kind,raw):
    t=raw.strip()
    if kind=='profile':
        m=re.fullmatch(r"(minimal|default|complete)|The profile is set to '(minimal|default|complete)'\.?",t)
        return (m.group(1) or m.group(2)) if m else None
    if kind=='rust-version':return t if VERSION.fullmatch(t) else None
    if kind=='kani-version':return t if KPAT.fullmatch(t) else None
    if kind=='components':
        parts=t.splitlines()
        if not parts or len(parts)!=len(set(parts)):return None
        known=sorted(c for c in parts if c in KNOWN_COMPONENTS)
        return {'known':known,'unknown_count':len(parts)-len(known)}
    raise ValueError('unknown identity observation kind')


def observe(label,kind,cmd,env):
    try:r=subprocess.run(cmd,env=env,capture_output=True,text=True,timeout=30,check=False)
    except (OSError,subprocess.TimeoutExpired) as e:return {'label':label,'kind':kind,'exit':None,'failure_type':type(e).__name__,'value':None}
    return {'label':label,'kind':kind,'exit':r.returncode,'value':parse(kind,r.stdout) if r.returncode==0 else None}

def accepted(row,expected):
    return row['exit']==0 and row['value']==expected
