#!/usr/bin/env python3
"""Offline census of three immutable Verus source files. Not a verifier invocation."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import sys

REV = "fb5279106582f89d3b3124a4650f55c31780443c"
FILES = {
    "source/rust_verify/src/config.rs": (35562, "8dacd4590d22c5f6df454b5aadfe7c20c0f7c739", "2581e757823b6f257bbac341bbc5a093a57168a57df9459df2e469df1314d7b9"),
    "source/rust_verify/src/attributes.rs": (88296, "33afa811e4289f0d3bcd3ae3af27a0620300e556", "cc945842d99d3f253de3e7cb56eef3f6ca494edd327df7346d6ef2f3adcbfd3e"),
    "source/vstd/vstd.rs": (5474, "9f02bf2d7069fb7e1db3a764255dcfad752e7658", "280f91d43d4c8f0ed703b45b587df6a2007b8dc252710c2e3133bb5e8c1e31ed"),
}
class Refused(ValueError):
    pass
def need(ok, reason):
    if not ok:
        raise Refused(reason)
def pinned(name, data):
    n, blob, sha = FILES[name]
    need(len(data) == n and hashlib.sha256(data).hexdigest() == sha and
         hashlib.sha1(b"blob " + str(n).encode() + b"\0" + data).hexdigest() == blob, "source_identity")
    return data.decode("utf-8").splitlines()
def constants(lines, prefix, lo, hi):
    return [m[1] for line in lines[lo-1:hi] if (m := re.fullmatch(
        r'const '+prefix+r'\w+: &str = "([^"]+)";', line))]
def cli(lines):
    top = [[i, "-V" if m[1] == "extended" else "--"+m[1].replace("_","-")]
           for i,line in enumerate(lines,1) if 333 <= i <= 493 and (m := re.match(r"    pub (\w+):",line))]
    log = constants(lines,"LOG_",57,70)
    triggers = constants(lines,"TRIGGERS_MODE_",91,95)
    extended = constants(lines,"EXTENDED_",113,124)
    via = re.findall(r'const CARGO_OPT_\w+: &str = "([^"]+)";',"\n".join(lines[581:616]))
    need(len(top)==len({n for _,n in top})==40 and top[-1][1]=="-V" and
         [len(log),len(triggers),len(extended),len(via)]==[14,5,12,3], "cli_shape")
    return dict(top=top, log_selectors=log, trigger_modes=triggers, experimental=extended, cargo_bridge=via)
def attrs(lines):
    names={}
    for key,lo,hi,indent in [("verifier",515,838,16),("macro_internal",840,1005,20),("verus",1006,1022,20)]:
        rows={}
        for i in range(lo-1,hi):
            if not lines[i].startswith(" "*indent+"AttrTree::Fun("):
                continue
            head="\n".join(lines[i:hi]).split("=>",1)[0]
            pat=re.match(r"\s*AttrTree::Fun\(\s*(?:_|span),\s*(\w+),",head)
            guard=re.split(r"\)\s+if\s+",head,maxsplit=1)
            need(pat is not None and len(guard)==2, "attribute_arm")
            hits=re.findall(r"\b"+pat[1]+r'\s*==\s*"([^"]+)"',guard[1])
            need(bool(hits),"attribute_key")
            for name in hits:
                rows.setdefault(name,[]).append(i+1)
        names[key]=rows
    need([len(v) for v in names.values()]==[69,45,2] and len(set().union(*names.values()))==104,"attribute_shape")
    return names
def vstd(lines):
    def cfg(i): return lines[i-1].strip() if lines[i-1].lstrip().startswith("#[cfg(") else "unconditional"
    modules=[[i+1,m[1],cfg(i)] for i,x in enumerate(lines) if 40<=i<=107 and (m:=re.fullmatch(r"pub mod (\w+);",x))]
    groups=[[i+1,m[1],cfg(i)] for i,x in enumerate(lines) if 118<=i<=165 and (m:=re.fullmatch(r"\s*(\w+(?:::\w+)+),",x))]
    need(len(modules)==len({n for _,n,_ in modules})==55 and len(groups)==len({n for _,n,_ in groups})==29,"vstd_shape")
    need(sorted(Counter(c for _,_,c in modules).values())==[1,2,2,4,46] and
         sorted(Counter(c for _,_,c in groups).values())==[1,2,4,22], "vstd_configuration")
    return dict(modules=modules, default_group_members=groups)
def inventory(data):
    need(set(data)==set(FILES),"input_names")
    funcs=(cli,attrs,vstd)
    return {"schema":1,"revision":REV,"scope":"source-only; no Verus, application, or proof result",
            "files":{n:{"git_blob":FILES[n][1],"sha256":FILES[n][2],"bytes":FILES[n][0],
                        "index":f(pinned(n,data[n]))} for n,f in zip(FILES,funcs)}}
def controls(original):
    cases=[]
    names=list(FILES)
    for n in names:
        cases.append((dict(original,**{n:b" "+original[n][1:]}),"source_identity"))
        cases.append(({p:b for p,b in original.items() if p!=n},"input_names"))
    cases.extend([(dict(original,extra=b""),"input_names"),
                  ({n:original[names[(i+1)%3]] for i,n in enumerate(names)},"source_identity")])
    for data,expected in cases:
        try: inventory(data)
        except Refused as ex: need(str(ex)==expected,"wrong_refusal")
        else: raise Refused("accepted_changed_input")
    return len(cases)
def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--upstream-root",type=Path,required=True,help="already available pinned Verus checkout")
    parser.add_argument("--self-check",action="store_true")
    args=parser.parse_args()
    root=args.upstream_root.resolve(strict=True)
    data={}
    for name,(size,_,_) in FILES.items():
        path=root/name
        need(path.resolve(strict=True)==path and path.is_file() and path.stat().st_size==size,"input_path")
        data[name]=path.read_bytes()
    out=inventory(data)
    if args.self_check:out["synthetic_refusals"]=controls(data)
    print(json.dumps(out,sort_keys=True,separators=(",",":")))
if __name__=="__main__":
    try:main()
    except (ValueError,OSError) as exc:sys.exit("inventory refused: "+type(exc).__name__)
