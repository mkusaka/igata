#!/usr/bin/env python3
"""Strict regular-file extraction of one already hash-pinned Verus zip."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import zipfile

BUNDLE_SHA="5ba9497f2f90cf652b3aced4b5cb259cac6345b69f47c4c704c6a8702e78ac75"
MAX_COMPRESSED=512*1024**2
MAX_EXPANDED=1024**3
MAX_MEMBER=512*1024**2
MAX_ENTRIES=20000
MAX_MANIFEST=4*1024**2
PATH=re.compile(r"[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)*")

def check(ok):
    if not ok:
        raise ValueError("zip_inventory_refused")

def file_hash(path):
    check(path.is_file() and not path.is_symlink() and path.resolve(strict=True)==path)
    with path.open("rb") as f:
        return hashlib.file_digest(f,"sha256").hexdigest()

def inventory(archive):
    entries=archive.infolist()
    check(0 < len(entries) <= MAX_ENTRIES)
    files={}
    listed=set()
    directories=set()
    expanded=0
    for info in entries:
        name=info.filename
        check(name==info.orig_filename and "\x00" not in name
              and name.isascii() and len(name)<=512 and not name.startswith("/")
              and "\\" not in name)
        is_dir=info.is_dir()
        logical=name[:-1] if is_dir else name
        check(PATH.fullmatch(logical) is not None)
        parts=logical.split("/")
        check(parts[0]=="verus-x86-linux" and all(p not in (".","..") for p in parts)
              and logical not in listed)
        listed.add(logical)
        check(info.create_system==3 and not (info.flag_bits&1)
              and info.compress_type in (zipfile.ZIP_STORED,zipfile.ZIP_DEFLATED))
        mode=(info.external_attr>>16)&0xffff
        check(not (mode&(stat.S_ISUID|stat.S_ISGID|stat.S_ISVTX)))
        if is_dir:
            check(stat.S_IFMT(mode)==stat.S_IFDIR and info.file_size==0)
            directories.add(logical)
        else:
            check(stat.S_IFMT(mode)==stat.S_IFREG and 0<=info.file_size<=MAX_MEMBER)
            check(len(parts)>1)
            expanded+=info.file_size
            check(expanded<=MAX_EXPANDED)
            files[logical]=(info,0o700 if mode&0o111 else 0o600)
        for i in range(1,len(parts)):
            directories.add("/".join(parts[:i]))
    check(not (set(files)&directories) and len(files)+len(directories)<=MAX_ENTRIES
          and "verus-x86-linux" in directories)
    return files,directories,expanded

def inventory_controls():
    # Synthetic ZipInfo metadata only; no archive download or file writes.
    def info(name, mode, size=0, system=3, encrypted=False, method=zipfile.ZIP_STORED):
        i=zipfile.ZipInfo(name)
        i.create_system=system
        i.external_attr=mode<<16
        i.file_size=size
        i.flag_bits=1 if encrypted else 0
        i.compress_type=method
        return i
    class Synthetic:
        def __init__(self,items):self.items=items
        def infolist(self):return self.items
    d=stat.S_IFDIR|0o755
    f=stat.S_IFREG|0o755
    root=info("verus-x86-linux/",d)
    item=info("verus-x86-linux/verus",f,8)
    files,dirs,total=inventory(Synthetic([root,item]))
    check(set(files)=={"verus-x86-linux/verus"} and dirs=={"verus-x86-linux"} and total==8)
    bad=[
        [root,item,item],
        [root,info("verus-x86-linux/../escape",f)],
        [root,info("/verus-x86-linux/abs",f)],
        [root,info("verus-x86-linux/link",stat.S_IFLNK|0o777)],
        [root,info("verus-x86-linux/unknown",f,system=0)],
        [root,info("verus-x86-linux/secret",f,encrypted=True)],
        [root,info("verus-x86-linux/other",f,method=zipfile.ZIP_BZIP2)],
        [root,info("verus-x86-linux/large",f,MAX_MEMBER+1)],
        [info("verus-x86-linux",f)],
        [root,info("verus-x86-linux/x",f),info("verus-x86-linux/x/y",f)],
        [root,info("verus-x86-linux/\u00e9",f)],
        [root,info("verus-x86-linux/pipe",stat.S_IFIFO|0o600)],
        [root,info("verus-x86-linux/nonempty/",d,1)],
        [root,info("verus-x86-linux/slash\\bad",f)],
        [root,info("verus-x86-linux/suid",f|stat.S_ISUID)],
        [root,info("verus-x86-linux/a",f,MAX_MEMBER),info("verus-x86-linux/b",f,MAX_MEMBER),
         info("verus-x86-linux/c",f,1)],
    ]
    for test in bad:
        try:inventory(Synthetic(test))
        except ValueError:pass
        else:raise ValueError("zip_inventory_control_accepted")
    return {"synthetic_accepts":1,"synthetic_refusals":len(bad)}

def write_manifest(target,data):
    raw=(json.dumps(data,sort_keys=True,separators=(",",":"))+"\n").encode("ascii")
    check(len(raw)<=MAX_MANIFEST and target.parent.resolve(strict=True)==target.parent)
    fd=os.open(target,os.O_WRONLY|os.O_CREAT|os.O_EXCL|os.O_NOFOLLOW,0o600)
    with os.fdopen(fd,"wb") as f:
        f.write(raw);f.flush();os.fsync(f.fileno())
    fd=os.open(target.parent,os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW)
    try:os.fsync(fd)
    finally:os.close(fd)
    check(target.read_bytes()==raw)

def main():
    p=argparse.ArgumentParser()
    p.add_argument("archive",type=Path)
    p.add_argument("destination",type=Path)
    p.add_argument("manifest",type=Path)
    a=p.parse_args()
    controls=inventory_controls()
    archive=a.archive.absolute()
    dest=a.destination.absolute()
    manifest=a.manifest.absolute()
    check(archive.stat().st_size<=MAX_COMPRESSED and file_hash(archive)==BUNDLE_SHA)
    check(dest.is_dir() and not dest.is_symlink() and dest.resolve(strict=True)==dest
          and stat.S_IMODE(dest.stat().st_mode)==0o700 and dest.stat().st_uid==os.geteuid()
          and not any(dest.iterdir()) and not manifest.exists()
          and dest.parent==archive.parent==manifest.parent
          and dest.stat().st_dev==archive.stat().st_dev)
    with zipfile.ZipFile(archive,"r") as z:
        files,dirs,declared=inventory(z)
        rows=[]
        for logical in sorted(dirs,key=lambda p:(p.count("/"),p)):
            target=dest/logical
            target.mkdir(mode=0o700,exist_ok=False)
            check(target.resolve(strict=True)==target and not target.is_symlink())
            rows.append({"path":logical,"kind":"dir","mode":448})
        extracted=0
        for logical,(info,mode) in sorted(files.items()):
            target=dest/logical
            check(target.parent.resolve(strict=True)==target.parent)
            digest=hashlib.sha256()
            count=0
            fd=os.open(target,os.O_WRONLY|os.O_CREAT|os.O_EXCL|os.O_NOFOLLOW,mode)
            with z.open(info,"r") as source,os.fdopen(fd,"wb") as sink:
                while True:
                    raw=source.read(64*1024)
                    if not raw:break
                    count+=len(raw);extracted+=len(raw)
                    check(count<=info.file_size and extracted<=declared and extracted<=MAX_EXPANDED)
                    digest.update(raw)
                    sink.write(raw)
                sink.flush();os.fsync(sink.fileno())
            check(count==info.file_size and target.stat().st_size==count
                  and stat.S_IMODE(target.stat().st_mode)==mode)
            rows.append({"path":logical,"kind":"file","mode":mode,"bytes":count,
                         "sha256":digest.hexdigest()})
        check(extracted==declared)
    check(file_hash(archive)==BUNDLE_SHA)
    write_manifest(manifest,{"bundle_sha256":BUNDLE_SHA,"expanded_bytes":extracted,
                             "entries":sorted(rows,key=lambda r:r["path"]),
                             "synthetic_inventory":controls})
    return 0

if __name__=="__main__":
    try:
        raise SystemExit(main())
    except Exception:
        # Never print raw archive paths or exception material.
        raise SystemExit(1)
