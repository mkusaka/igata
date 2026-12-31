#!/usr/bin/env python3
"""Bounded actual DuckDB emitted shard opt0/1/s size and tiny oracle preflight."""
from __future__ import annotations
import argparse,collections,hashlib,json,mmap,os,pathlib,platform,re,shutil,signal,struct,subprocess,sys,time
ROOT=pathlib.Path(__file__).resolve().parents[2]
PROFILES=("0","1","s")
FLAGS=["-C","link-arg=-fuse-ld=mold","-C","link-arg=-Wl,--thread-count=1","-C","code-model=large"]
MIN_DISK=20*1024**3
MIN_MEM_KIB=4*1024**2
CAP=2*1024**3
CASE="generated_guest_calls_only_known_constructor_hooks"
TEST="duckdb-constructor-host-tests"
PIN_RUST_COMMIT="20ddd01716a87c0fcf06ae4752d85a4abc15bcdf"

def require(ok,reason):
    if not ok:raise RuntimeError(reason)
def digest(path):
    h=hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda:f.read(1024*1024),b""):h.update(block)
    return h.hexdigest()
def put(path,data):
    tmp=path.with_suffix(path.suffix+".tmp")
    tmp.write_text(json.dumps(data,indent=2)+"\n");tmp.replace(path)
def tree(root):
    result={}
    for path in sorted(root.rglob("*")):
        require(not path.is_symlink(),"unexpected symlink in generated tree")
        if path.is_file():result[path.relative_to(root).as_posix()]=digest(path)
    return result
def actual_env(profile=None,flags=False):
    env=dict(os.environ)
    for key in ("RUSTFLAGS","CARGO_ENCODED_RUSTFLAGS","CARGO_PROFILE_DEV_OPT_LEVEL","CARGO_PROFILE_DEV_LTO","CARGO_PROFILE_DEV_CODEGEN_UNITS",
                "CARGO_PROFILE_DEV_DEBUG_ASSERTIONS","CARGO_PROFILE_DEV_OVERFLOW_CHECKS","CARGO_TARGET_DIR"):
        require(not env.get(key),"unexpected preexisting Cargo profile/flags/target override")
    env.update(CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0",CARGO_BUILD_JOBS="1",CARGO_NET_OFFLINE="true",LC_ALL="C")
    if profile is not None:env["CARGO_PROFILE_DEV_OPT_LEVEL"]=profile
    if flags:env["CARGO_ENCODED_RUSTFLAGS"]="\x1f".join(FLAGS)
    return env
def memory():
    kv={}
    for line in pathlib.Path("/proc/meminfo").read_text().splitlines():
        key,_,value=line.partition(":")
        if key in ("MemTotal","MemAvailable"):kv[key]=int(value.split()[0])
    require("MemAvailable" in kv,"MemAvailable unavailable")
    entry=next((x[3:] for x in pathlib.Path("/proc/self/cgroup").read_text().splitlines() if x.startswith("0::")),None)
    require(entry is not None,"cgroup v2 memory evidence unavailable")
    root=pathlib.Path("/sys/fs/cgroup").resolve();cg=(root/entry.lstrip("/")).resolve()
    require(cg.is_relative_to(root),"unexpected cgroup path")
    events={k:int(v) for k,v in (line.split() for line in (cg/"memory.events").read_text().splitlines())}
    require("oom" in events and "oom_kill" in events,"missing OOM counters")
    info={}
    for key in ("memory.max","memory.current","memory.peak"):
        raw=(cg/key).read_text().strip();info[key]=int(raw) if raw.isdecimal() else raw
    return {"host_kib":kv,"events":events,"limits":info}
def tree_bytes(path,live=False):
    # Live compilation can unlink a file between scan and lstat. Retry
    # only that known ENOENT, at most three total attempts, never ignore
    # other errors or final-state incompleteness.
    for attempt in range(3 if live else 1):
        total=0
        try:
            if not path.exists():return 0
            for base,dirs,files in os.walk(path,followlinks=False,onerror=lambda exc: (_ for _ in ()).throw(exc)):
                for n in files:
                    p=pathlib.Path(base)/n
                    total+=p.lstat().st_blocks*512
            return total
        except FileNotFoundError:
            if not live or attempt==2:raise
    raise RuntimeError("unreachable tree size retry")
def terminate(proc):
    if proc.poll() is None:
        try:os.killpg(proc.pid,signal.SIGTERM)
        except ProcessLookupError:pass
        try:proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            try:os.killpg(proc.pid,signal.SIGKILL)
            except ProcessLookupError:pass
            proc.wait()
def guarded(command,cwd,env,logs,name,watch,budget=720,cap=CAP):
    stdout=logs/(name+".stdout.log");stderr=logs/(name+".stderr.log")
    timing=logs/(name+".time.log");samples=logs/(name+".resource.jsonl")
    start=time.monotonic();before=memory();disk_before=shutil.disk_usage(logs).free
    reason=None;exit=None
    require(disk_before>=MIN_DISK and before["host_kib"]["MemAvailable"]>=MIN_MEM_KIB,"preflight resource boundary")
    with stdout.open("wb") as out,stderr.open("wb") as err,samples.open("w") as raw:
        proc=subprocess.Popen(["/usr/bin/time","-v","-o",str(timing),*command],cwd=cwd,env=env,stdout=out,stderr=err,start_new_session=True)
        try:
            while proc.poll() is None:
                try:
                    now=memory();free=shutil.disk_usage(logs).free;used=tree_bytes(watch,live=True)
                    elapsed=time.monotonic()-start
                    row={"elapsed_s":round(elapsed,2),"disk_free":free,"watched_bytes":used,"memory":now}
                    raw.write(json.dumps(row,separators=(",",":"))+"\n");raw.flush()
                    if free<MIN_DISK or now["host_kib"]["MemAvailable"]<MIN_MEM_KIB or used>cap:
                        reason="resource boundary";break
                    if any(now["events"][k]>before["events"][k] for k in ("oom","oom_kill")):
                        reason="OOM event increment";break
                    if elapsed>budget:reason="stage timeout";break
                except (OSError,RuntimeError,ValueError,KeyError) as exc:
                    reason="resource observation failed: "+type(exc).__name__;break
                try:proc.wait(timeout=1)
                except subprocess.TimeoutExpired:pass
            if reason is not None:terminate(proc)
            exit=proc.wait()
        finally:terminate(proc)
    after=memory();disk_after=shutil.disk_usage(logs).free;final_size=tree_bytes(watch)
    if disk_after<MIN_DISK or after["host_kib"]["MemAvailable"]<MIN_MEM_KIB or final_size>cap:
        reason=reason or "final resource boundary"
    if any(after["events"][k]>before["events"][k] for k in ("oom","oom_kill")):reason=reason or "final OOM event increment"
    time_text=timing.read_text(errors="replace") if timing.is_file() else ""
    rss=re.findall(r"(?m)^\s*Maximum resident set size \(kbytes\): (\d+)\s*$",time_text)
    if len(rss)!=1:reason=reason or "missing exact per-stage GNU time RSS"
    result={"exit":exit,"status":"accepted" if exit==0 and reason is None else "unaccepted","reason":reason,
        "elapsed_s":round(time.monotonic()-start,3),"max_child_rss_kib":int(rss[0]) if len(rss)==1 else None,
        "disk_free_before":disk_before,"disk_free_after":disk_after,"watched_bytes_final":final_size,
        "memory_before":before,"memory_after":after,
        "logs":{p.name:digest(p) for p in (stdout,stderr,timing,samples) if p.is_file()}}
    put(logs/(name+".receipt.json"),result)
    return result
def group_inventory(guest,count=256):
    src=guest/"src";groups=[];seen=set()
    for i in range(count):
        file=src/f"group{i}.rs";manifest=src/f"group{i}"/"Cargo.toml"
        require(file.is_file() and manifest.is_file() and not file.is_symlink() and not manifest.is_symlink(),"actual group missing")
        text=file.read_text();parts=re.findall(r'(?m)^include!\("(part\d+\.rs)"\);$',text)
        require(parts and text.count("include!(")==len(parts),"unknown group include shape")
        require(len(set(parts))==len(parts) and not seen.intersection(parts),"part assigned to multiple groups")
        seen.update(parts);sizes={};hashes={}
        for name in parts:
            p=src/name;require(p.is_file() and not p.is_symlink() and p.resolve().is_relative_to(src.resolve()),"missing/external group part")
            sizes[name]=p.stat().st_size;hashes[name]=digest(p)
        groups.append({"index":i,"package":f"igata-group{i}","included_source_bytes":sum(sizes.values())+file.stat().st_size,
           "group_sha256":digest(file),"manifest_sha256":digest(manifest),"part_hashes":hashes})
    actual={p.name for p in src.glob("part*.rs")}
    require(seen==actual,"generated part inventory incomplete")
    return groups
def select(groups):
    ids={g["index"] for g in groups};require({0,240}<=ids,"missing representative fixed groups")
    distinct=sorted((g for g in groups if g["index"] not in (0,240)),key=lambda g:(-g["included_source_bytes"],g["index"]))
    require(bool(distinct),"no third actual representative group")
    return [0,240,distinct[0]["index"]]
def closure(meta,guest,chosen):
    by_name={p["name"]:p for p in meta["packages"]}
    require(len(by_name)==len(meta["packages"]),"duplicate package name")
    allowed_names={"igata-support",*(f"igata-group{i}" for i in chosen)}
    expected_names={"igata-guest","igata-support",*(f"igata-group{i}" for i in range(256))}
    require(set(by_name)==expected_names,"unexpected generated package inventory")
    for name,p in by_name.items():
        manifest=pathlib.Path(p["manifest_path"])
        require(p["source"] is None and manifest.is_file() and not manifest.is_symlink() and manifest.resolve().is_relative_to(guest.resolve()),
            "registry or external generated dependency")
        require(len([t for t in p["targets"] if t["kind"]==["lib"]])==1,"unexpected generated library target")
    nodes={n["id"]:n["dependencies"] for n in meta["resolve"]["nodes"]}
    ids={by_name[n]["id"] for n in allowed_names};visited=set();pending=[by_name[f"igata-group{i}"]["id"] for i in chosen]
    while pending:
        i=pending.pop()
        if i in visited:continue
        require(i in nodes,"unresolved dependency");visited.add(i);pending.extend(nodes[i])
    require(visited==ids and len(visited)==4,"selected crate closure not exact bounded group+support set")
    return {by_name[n]["id"]:n for n in allowed_names}
def cargo_artifacts(path,target,ids,profile):
    found={}
    for line in path.read_text().splitlines():
        try:item=json.loads(line)
        except json.JSONDecodeError:raise RuntimeError("unexpected non-JSON cargo stdout")
        if item.get("reason")!="compiler-artifact":continue
        package=item.get("package_id");require(package in ids,"unexpected compiled package")
        name=ids[package];require(name not in found,"duplicate compiled crate receipt")
        p=item["profile"]
        require(str(p["opt_level"])==profile and p.get("debuginfo") in (None,0) and p.get("test") is False and item.get("fresh") is False,
                "Cargo profile mismatch, test, or fresh reuse")
        require(item["target"]["kind"]==["lib"] and item.get("executable") is None,"unexpected non-library Cargo artifact")
        files=[pathlib.Path(n) for n in item["filenames"] if n.endswith(".rlib")]
        require(len(files)==1,"expected one rlib per selected package")
        f=files[0]
        require(f.is_file() and not f.is_symlink() and f.resolve().is_relative_to(target.resolve()),"reported rlib outside fresh target")
        found[name]={"archive":f,"profile":p}
    require(set(found)==set(ids.values()),"incomplete selected artifact inventory")
    return found
SEC=re.compile(r"^\s*\[\s*(\d+)\]\s+(\S+)\s+(\S+)\s+[0-9a-fA-F]+\s+[0-9a-fA-F]+\s+([0-9a-fA-F]+)\s+[0-9a-fA-F]+\s+(?:([A-Za-z]+)\s+)?\d+\s+\d+\s+(\d+)\s*$")
def parse_sections(path):
    members={};current=None;meta=0
    with path.open(errors="strict") as stream:
        for line in stream:
            if line.startswith("File:"):
                m=re.search(r"\(([^()]+)\)\s*$",line);require(m is not None,"missing archive member identity")
                name=m.group(1)
                if name in ("lib.rmeta","lib.rmeta-link"):current=None;meta+=1;continue
                require(name.endswith(".o") and name not in members,"unknown or duplicate archive object member")
                current=collections.Counter();members[name]=current;continue
            if current is None or not re.match(r"^\s*\[\s*\d+\]",line):continue
            if re.match(r"^\s*\[\s*0\]",line):continue
            m=SEC.fullmatch(line)
            require(m is not None,"unparsed ELF section in actual object")
            _,name,kind,size,flags,align=m.groups();flags=flags or "";n=int(size,16)
            if "A" not in flags:continue
            current["alloc_sections"]+=1;current["max_alignment"]=max(current["max_alignment"],int(align))
            if kind=="NOBITS":
                current["allocated_nobits"]+=n;continue
            current["allocated_filebacked"]+=n
            if "X" in flags:current["executable_text"]+=n
            elif "W" in flags:current["allocated_writable"]+=n
            else:
                current["allocated_readonly"]+=n
                if name.startswith((".rodata",".lrodata")):current["rodata"]+=n
    require(members and meta>=1,"actual archive object/metadata inventory absent")
    total=collections.Counter()
    for row in members.values():
        for k,v in row.items():
            if k=="max_alignment":total[k]=max(total[k],v)
            else:total[k]+=v
    require(total["executable_text"]>0 and total["allocated_filebacked"]>0,"no allocated actual object code")
    return {"members":{k:dict(v) for k,v in members.items()},"metadata_members":meta,"totals":dict(total)}
# Read ELF64 section headers directly rather than treating GNU readelf's
# human-oriented columns as the measurement format. Readelf observations
# are retained and independently cross-checked below.
ELF_HEADER=struct.Struct("<16sHHIQQQIHHHHHH")
SECTION_HEADER=struct.Struct("<IIQQQQIIQQ")

def archive_members(data):
    require(data[:8]==b"!<arch>\n","expected regular GNU ar archive (not thin)")
    pos=8;longnames=None;special=set();members={}
    while pos<len(data):
        require(pos+60<=len(data),"truncated ar member header")
        header=data[pos:pos+60]
        require(header[-2:]==b"`\n","invalid ar member header")
        token=header[:16].rstrip(b" ");size=header[48:58].strip()
        require(re.fullmatch(rb"[0-9]+",size) is not None,"invalid ar member size")
        start=pos+60;end=start+int(size)
        require(end<=len(data),"ar member exceeds archive bounds")
        if token in (b"/",b"/SYM64/",b"//"):
            require(token not in special,"duplicate special ar member")
            special.add(token)
            if token==b"//":
                require(end-start<=16*1024*1024,"oversized GNU ar name table")
                table=data[start:end];longnames={};i=0
                while i<len(table):
                    if i+1==len(table) and table[i:i+1]==b"\n":break # GNU table alignment fill
                    j=table.find(b"/\n",i)
                    require(j>i,"invalid GNU ar name table entry")
                    longnames[i]=table[i:j];i=j+2
        else:
            if re.fullmatch(rb"/[0-9]+",token):
                offset=int(token[1:]);require(longnames is not None and offset in longnames,"ambiguous GNU ar long-name offset")
                rawname=longnames[offset]
            else:
                require(token.endswith(b"/") and not token.startswith(b"/"),"unsupported ar name encoding")
                rawname=token[:-1]
            name=rawname.decode("ascii","strict")
            require(re.fullmatch(r"[A-Za-z0-9_.+-]+",name) is not None and name not in members,"invalid or duplicate archive member name")
            require(name in ("lib.rmeta","lib.rmeta-link") or name.endswith(".o"),"unexpected archive member type")
            require(end>start,"empty archive member")
            members[name]=(start,end)
        if end%2:
            require(end<len(data) and data[end:end+1]==b"\n","invalid ar member alignment padding")
        pos=end+(end%2)
    require(pos==len(data) and any(n.endswith(".o") for n in members) and "lib.rmeta" in members,"incomplete Rust rlib archive")
    return members

def elf_sections(data,start,end):
    size=end-start;require(size>=ELF_HEADER.size,"truncated ELF header")
    ident,kind,machine,version,entry,phoff,shoff,flags,ehsize,phentsize,phnum,shentsize,shnum,shstrndx=ELF_HEADER.unpack_from(data,start)
    require(ident[:7]==b"\x7fELF\x02\x01\x01" and kind==1 and machine==62 and version==1,"expected ELF64 little-endian x86_64 relocatable object")
    require(ehsize==ELF_HEADER.size and phnum==0 and phoff==0 and shentsize==SECTION_HEADER.size,"invalid ELF relocatable header dimensions")
    require(shoff>=ehsize and shoff<=size-SECTION_HEADER.size and shoff%8==0,"invalid ELF section-header offset")
    def row(index):return SECTION_HEADER.unpack_from(data,start+shoff+index*SECTION_HEADER.size)
    zero=row(0)
    require(zero[0]==0 and zero[1]==0 and zero[2]==0 and zero[3]==0 and zero[4]==0 and zero[8]==0 and zero[9]==0,"invalid ELF null section")
    if shnum==0:
        count=zero[5];require(count>=0xff00,"invalid extended ELF section count")
    else:
        count=shnum;require(shnum<0xff00 and zero[5]==0,"ambiguous ELF section count")
    if shstrndx==0xffff:
        names_index=zero[6];require(names_index>=0xff00,"invalid extended ELF string-table index")
    else:
        names_index=shstrndx;require(shstrndx<0xff00 and zero[6]==0,"ambiguous ELF string-table index")
    require(0<count<=(size-shoff)//SECTION_HEADER.size and count<=1_000_000 and 0<names_index<count and zero[7]==0,"ELF section table bounds or indexes invalid")
    name_row=row(names_index);require(name_row[1]==3,"ELF section-name table is not STRTAB")
    table_off,table_size=name_row[4:6]
    require(table_off<=size and 0<table_size<=size-table_off and table_size<=64*1024*1024,"ELF section-name table exceeds object bounds")
    table_start=start+table_off;table_end=table_start+table_size
    require(data[table_start:table_start+1]==b"\0" and data[table_end-1:table_end]==b"\0","malformed ELF section-name table")
    sections=[];totals=collections.Counter()
    for index in range(count):
        name_index,typ,flg,addr,off,n,link,info,align,entsize=row(index)
        if index==0:
            sections.append(("",0,0,0,0));continue
        require(typ!=0 and name_index<table_size,"invalid ELF section type/name index")
        finish=data.find(b"\0",table_start+name_index,table_end)
        require(finish>=0,"unterminated ELF section name")
        name=data[table_start+name_index:finish].decode("ascii","strict")
        require(all(32<=ord(c)<127 for c in name),"invalid ELF section-name characters")
        require(link<count and (not(flg & 0x40) or info<count),"invalid ELF section link/info index")
        require(align==0 or align&(align-1)==0,"invalid ELF section alignment")
        require(entsize==0 or n%entsize==0,"invalid ELF section entry size")
        if typ!=8: # NOBITS occupies no bytes in the file
            require(off<=size and n<=size-off,"ELF section contents exceed member bounds")
        if typ in (4,9): # RELA / REL target section and symbol table
            require(0<link<count and 0<info<count,"invalid ELF relocation section indexes")
        sections.append((name,typ,flg,n,align))
        if not(flg&2):continue
        totals["alloc_sections"]+=1;totals["max_alignment"]=max(totals["max_alignment"],align)
        if typ==8:
            totals["allocated_nobits"]+=n;continue
        totals["allocated_filebacked"]+=n
        if flg&4:totals["executable_text"]+=n
        elif flg&1:totals["allocated_writable"]+=n
        else:
            totals["allocated_readonly"]+=n
            if name.startswith((".rodata",".lrodata")):totals["rodata"]+=n
    return sections,totals

def crosscheck_readelf(path,inventory):
    # Every archive member and every ELF section index must occur exactly
    # once in the independent readelf observation. For rows whose legacy
    # textual grammar parses, also compare the name, size, alignment and
    # SHF_ALLOC/WRITE/EXECINSTR. Unknown textual formats are recorded by index
    # and row digest, not dropped from binary measurement or deemed zero.
    seen=set();active=None;indexes=set();count=None;checked=0;unparsed_count=0;unparsed=[];truncated_names=0
    def finish():
        if active is None:return
        rows=inventory[active]
        if rows is not None:
            require(count==len(rows) and indexes==set(range(len(rows))),"readelf object section count/index mismatch")
    with path.open(errors="strict") as stream:
        for line in stream:
            if line.startswith("File:"):
                finish();m=re.search(r"\(([^()]+)\)\s*$",line)
                require(m is not None and m.group(1) in inventory and m.group(1) not in seen,"readelf archive member identity mismatch")
                active=m.group(1);seen.add(active);indexes=set();count=None;continue
            if active is None or inventory[active] is None:continue
            header=re.search(r"^There are (\d+) section headers, starting at offset ",line)
            if header:
                require(count is None,"duplicate readelf section count");count=int(header.group(1));continue
            match=re.match(r"^\s*\[\s*(\d+)\]",line)
            if not match:continue
            index=int(match.group(1));rows=inventory[active]
            require(index<len(rows) and index not in indexes,"duplicate/out-of-range readelf section index")
            indexes.add(index)
            if index==0:continue
            parsed=SEC.fullmatch(line)
            if parsed is None:
                unparsed_count+=1
                if len(unparsed)<8:unparsed.append({"member":active,"index":index,"row_sha256":hashlib.sha256(line.encode()).hexdigest()})
                continue
            _,name,kind,hex_size,flags,alignment=parsed.groups();flags=flags or ""
            binary_name,typ,flg,n,align=rows[index]
            if name!=binary_name:
                require(len(name)==256 and len(binary_name)>256 and binary_name.startswith(name),"readelf section name contradicts binary ELF section")
                truncated_names+=1
            require((int(hex_size,16),int(alignment),"A" in flags,"W" in flags,"X" in flags,kind=="NOBITS")==
                (n,align,bool(flg&2),bool(flg&1),bool(flg&4),typ==8),"readelf textual row contradicts binary ELF section")
            checked+=1
        finish()
    require(seen==set(inventory),"readelf archive inventory incomplete")
    return {"members":len(seen),"checked_text_rows":checked,"truncated_text_names":truncated_names,"unparsed_text_rows":unparsed_count,"unparsed_examples":unparsed,"binary_section_indexes_crosschecked":sum(len(x) for x in inventory.values() if x is not None)}

def parse_archive_sections(archive,readelf_log):
    inventory={};members={};meta=0;total=collections.Counter()
    with archive.open("rb") as f,mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ) as data:
        for name,(start,end) in archive_members(data).items():
            if name in ("lib.rmeta","lib.rmeta-link"):
                inventory[name]=None;meta+=1;continue
            rows,stats=elf_sections(data,start,end);inventory[name]=rows;members[name]=dict(stats)
            for key,value in stats.items():
                if key=="max_alignment":total[key]=max(total[key],value)
                else:total[key]+=value
    require(total["executable_text"]>0 and total["allocated_filebacked"]>0,"no allocated actual ELF code")
    cross=crosscheck_readelf(readelf_log,inventory)
    return {"members":members,"metadata_members":meta,"totals":dict(total),"measurement":"ELF64 binary section headers","readelf_crosscheck":cross}

def archive_evidence(archive,logs,name):
    sec=logs/(name+".sections.log");rel=logs/(name+".relocations.log")
    for arg,path in (("-SW",sec),("-rW",rel)):
        with path.open("wb") as f:
            subprocess.run(["readelf",arg,str(archive)],stdout=f,stderr=subprocess.STDOUT,timeout=120,check=True,env=dict(os.environ,LC_ALL="C"))
        require(path.stat().st_size<=CAP and shutil.disk_usage(logs).free>=MIN_DISK and
                memory()["host_kib"]["MemAvailable"]>=MIN_MEM_KIB,"ELF observation resource boundary")
    counts=collections.Counter()
    with rel.open() as f:
        for line in f:
            counts.update(re.findall(r"\bR_X86_64_[A-Z0-9_]+\b",line))
    require(bool(counts),"no actual x86_64 relocations observed")
    return {"archive":archive.name,"archive_sha256":digest(archive),"archive_bytes":archive.stat().st_size,
        "sections_log_sha256":digest(sec),"relocations_log_sha256":digest(rel),
        "sections":parse_archive_sections(archive,sec),"relocations":dict(counts)}
def accepted(result,phase):
    require(result["status"]=="accepted",phase+" not completed")
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--archive",type=pathlib.Path,required=True);p.add_argument("--work",type=pathlib.Path,required=True)
    a=p.parse_args();work=a.work.resolve();work.mkdir(parents=True,exist_ok=False)
    logs=work/"logs";logs.mkdir()
    e={"status":"unverified","scope":"representative three actual DuckDB emitted group libraries + support opt0/1/s, and tiny actual native oracle; no giant constructor root execution",
       "profiles":{},"stages":{},"candidate_margin_not_a_link_proof":True}
    try:
        compiler=a.igata_bin.resolve(strict=True);archive=a.archive.resolve(strict=True)
        require(platform.machine()=="x86_64" and sys.platform=="linux","not native x86_64/Linux")
        rustc=subprocess.check_output(["rustc","-Vv"],text=True)
        mold=subprocess.check_output(["mold","--version"],text=True).strip()
        require(PIN_RUST_COMMIT in rustc and "host: x86_64-unknown-linux-gnu" in rustc and "release: 1.100.1" in rustc and "LLVM version: 23.1.5" in rustc and mold.startswith("mold 2.30.0"),"previous toolchain/linker exact pin differs")
        e["toolchain"]={"rustc":rustc,"mold":mold,"cargo":subprocess.check_output(["cargo","--version"],text=True).strip(),
            "node":subprocess.check_output(["node","--version"],text=True).strip(),"readelf":subprocess.check_output(["readelf","--version"],text=True).splitlines()[0]}
        e["compiler_sha256"]=digest(compiler);e["archive_sha256"]=digest(archive)
        revision=subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip()
        require(re.fullmatch(r"[0-9a-f]{64}",revision) is not None,"expected exact SHA256 repo checkout")
        e["checkout_revision"]=revision
        e["repo_input_hashes"]={n:digest(ROOT/n) for n in ("Cargo.toml","Cargo.lock","scripts/duckdb-wasm-abi.sh",
            "scripts/workloads/duckdb-constructor-check.py","scripts/workloads/duckdb-constructor-host.wat",
            "scripts/workloads/duckdb-constructor-host-tests.rs","scripts/workloads/duckdb-reference.cjs",
            "scripts/workloads/duckdb-link-fixture.cjs")}
        official=work/"official"
        env=actual_env();env["IGATA_BIN"]=str(compiler)
        # Existing official generate-only mode verifies archive SHA512.
        accepted(e["stages"].setdefault("generate",guarded(["bash",str(ROOT/"scripts/duckdb-wasm-abi.sh"),"--prepare-constructors",str(official),str(archive)],ROOT,env,logs,"generate",official,budget=300)),"generation")
        guest=official/"guest"
        e["wasm_sha256"]=digest(official/"duckdb-mvp.wasm")
        e["reference_sha256"]={p.name:digest(p) for p in sorted(official.iterdir()) if p.is_file() and p.name not in ("duckdb-wasm-1.32.0.tgz","duckdb-mvp.wasm")}
        accepted(e["stages"].setdefault("lock",guarded(["cargo","generate-lockfile","--offline","--manifest-path",str(guest/"Cargo.toml")],ROOT,env,logs,"lock",guest,budget=60)),"lock")
        manifest=tree(guest);put(logs/"generated-source-hashes.json",manifest);e["source_inventory_sha256"]=digest(logs/"generated-source-hashes.json");e["guest_lock_sha256"]=manifest["Cargo.lock"]
        accepted(e["stages"].setdefault("metadata",guarded(["cargo","metadata","--offline","--locked","--format-version","1","--manifest-path",str(guest/"Cargo.toml")],ROOT,env,logs,"metadata",guest,budget=60)),"metadata")
        meta=json.loads((logs/"metadata.stdout.log").read_text());groups=group_inventory(guest);selected=select(groups);ids=closure(meta,guest,selected)
        put(logs/"group-source-inventory.json",groups)
        e.update(selected_groups=selected,selected_packages=sorted(ids.values()),group_source_inventory_sha256=digest(logs/"group-source-inventory.json"))
        tiny=work/"tiny-original";tiny.mkdir()
        wat=ROOT/"scripts/workloads/duckdb-constructor-host.wat"
        accepted(e["stages"].setdefault("tiny_generate",guarded([str(compiler),"compile",str(wat),"-o",str(tiny/"guest"),"--split-crates","2"],ROOT,env,logs,"tiny-generate",tiny,budget=120)),"tiny generation")
        tests=tiny/"guest/tests";tests.mkdir()
        for n in (TEST+".rs","duckdb-init-host.rs","duckdb-loader-host.rs","duckdb-table-fixture.rs"):shutil.copyfile(ROOT/"scripts/workloads"/n,tests/n)
        accepted(e["stages"].setdefault("tiny_lock",guarded(["cargo","generate-lockfile","--offline","--manifest-path",str(tiny/"guest/Cargo.toml")],ROOT,env,logs,"tiny-lock",tiny,budget=60)),"tiny lock")
        tiny_hashes=tree(tiny/"guest");put(logs/"tiny-source-hashes.json",tiny_hashes);e["tiny_source_inventory_sha256"]=digest(logs/"tiny-source-hashes.json")
        # Existing shared diagnostic script intentionally remains untouched.
        # Its CARGO override is scoped to this tiny test and forces a locked
        # invocation, preserving the same official host oracle and flags.
        actual_cargo=shutil.which("cargo");require(actual_cargo is not None,"missing pinned Cargo")
        wrapper=work/"tiny-locked-cargo.sh"
        wrapper.write_text('#!/bin/sh\nset -eu\n[ "$1" = test ] || exit 64\nexec "$IGATA_PREFLIGHT_REAL_CARGO" "$@" --locked\n')
        wrapper.chmod(0o700)
        e["tiny_cargo_wrapper_sha256"]=digest(wrapper)
        base=None
        for profile in PROFILES:
            profile_dir=work/("opt-"+profile);profile_dir.mkdir();target=profile_dir/"target";plogs=profile_dir/"logs";plogs.mkdir()
            penv=actual_env(profile,flags=True)
            cmd=["cargo","build","--locked","--offline","-j1","--lib","--manifest-path",str(guest/"Cargo.toml"),"--target-dir",str(target),"--message-format=json"]
            for idx in selected:cmd.extend(["--package",f"igata-group{idx}"])
            rec={"command_package_names":[f"igata-group{i}" for i in selected],"code_model":"large","rustflags":FLAGS,"opt_level":profile}
            e["profiles"][profile]=rec;put(logs/"progress.json",e)
            rec["compile"]=guarded(cmd,ROOT,penv,plogs,"compile",target,budget=720);accepted(rec["compile"],"representative compile")
            artifacts=cargo_artifacts(plogs/"compile.stdout.log",target,ids,profile)
            for n,v in artifacts.items():
                noopt={k:x for k,x in v["profile"].items() if k!="opt_level"}
                if profile=="0":continue
                require(noopt=={k:x for k,x in base[n]["profile"].items() if k!="opt_level"},"unexpected non-optimization Cargo profile difference")
            result={}
            for n,item in sorted(artifacts.items()):result[n]={"profile":item["profile"],**archive_evidence(item["archive"],plogs,n)}
            if profile=="0":base=result
            rec["archives"]=result
            require(tree(guest)==manifest,"generated sources or lock changed during profile")
            # separate tiny actual oracle with exact same opt setting;
            # existing diagnostic runner rejects preexisting Rust flags.
            case=profile_dir/"tiny";case.mkdir();shutil.copytree(tiny/"guest",case/"guest")
            require(tree(case/"guest")==tiny_hashes,"tiny profile source differs")
            tenv=actual_env(profile);tenv.update(CARGO=str(wrapper),IGATA_PREFLIGHT_REAL_CARGO=actual_cargo)
            script=str(ROOT/"scripts/workloads/duckdb-constructor-check.py")
            common=[sys.executable,script,"--work",str(case),"--test-name",TEST,"--required-case",CASE,"--min-passed","8"]
            rec["tiny_build"]=guarded([*common,"--stage","build","--mold-single-thread","--large-code-model"],ROOT,tenv,plogs,"tiny-build",case,budget=240)
            accepted(rec["tiny_build"],"tiny native build")
            br=json.loads((case/"diagnostics/build.json").read_text())
            require(br["exit"]==0 and br["mold_comment_observed"] is True and br["link"]["code_model"]=="large" and br["link"]["rustflags"]==FLAGS,"tiny actual linker flag receipt mismatch")
            tiny_artifacts=[]
            for raw_line in (case/"diagnostics/cargo-build.jsonl").read_text().splitlines():
                item=json.loads(raw_line)
                if item.get("reason")=="compiler-artifact":
                    item_profile=item["profile"]
                    require(str(item_profile["opt_level"])==profile and item_profile.get("debuginfo") in (None,0) and item.get("fresh") is False,
                            "tiny actual Cargo profile differs")
                    if TEST==item["target"]["name"] and "test" in item["target"]["kind"]:tiny_artifacts.append(item)
            require(len(tiny_artifacts)==1 and tiny_artifacts[0]["profile"]["test"] is True,"missing exact tiny test profile identity")
            rec["tiny_test_cargo_profile"]=tiny_artifacts[0]["profile"]
            rec["tiny_execute"]=guarded([*common,"--stage","execute"],ROOT,tenv,plogs,"tiny-execute",case,budget=120)
            accepted(rec["tiny_execute"],"tiny actual execution")
            er=json.loads((case/"diagnostics/execute.json").read_text());raw=(case/"diagnostics/test.log").read_text()
            require(er["exit"]==0 and er["required_case_passed"] is True and er["test_binary_sha256"]==br["test_binary_sha256"] and
                   len(re.findall(r"(?m)^test result: ok\. 8 passed; 0 failed; 0 ignored;",raw))==1,
                   "tiny oracle exact eight tests missing")
            require(tree(case/"guest")==tiny_hashes,"tiny ordinary source or lock changed")
            rec["tiny_oracle"]={"passed":8,"failed":0,"ignored":0,"required_case":CASE,"binary_sha256":br["test_binary_sha256"],"test_log_sha256":digest(case/"diagnostics/test.log")}
            put(logs/"progress.json",e)
        for profile in ("1","s"):
            ratios={}
            for i in selected:
                n=f"igata-group{i}";initial=base[n]["sections"]["totals"];test=e["profiles"][profile]["archives"][n]["sections"]["totals"]
                ratios[n]={k:test[k]/initial[k] for k in ("executable_text","allocated_filebacked")}
            e["profiles"][profile]["sample_size_ratios"]=ratios
        e["preliminary_margin_candidates"]=[p for p in ("1","s") if all(v<=0.75 for ratios in e["profiles"][p]["sample_size_ratios"].values() for v in ratios.values())]
        e["status"]="completed_representative_preflight_only"
    except Exception as exc:
        e["status"]="preflight_unaccepted";e["failure_category"]=type(exc).__name__;e["reason"]=str(exc)
    finally:
        put(logs/"final-receipt.json",e)
        compact={"status":e["status"],"scope":e["scope"],"selected_groups":e.get("selected_groups"),"profile_results":{},
                 "preliminary_margin_candidates":e.get("preliminary_margin_candidates",[]),"candidate_margin_not_a_link_proof":True,
                 "final_receipt_sha256":digest(logs/"final-receipt.json")}
        for opt,r in e["profiles"].items():
            compact["profile_results"][opt]={"compile":{k:v for k,v in r.get("compile",{}).items() if k in ("status","exit","elapsed_s","max_child_rss_kib")},
                "archives":{n:{k:x["sections"]["totals"][k] for k in ("executable_text","allocated_filebacked")} for n,x in r.get("archives",{}).items()},
                "tiny_oracle":r.get("tiny_oracle"),"sample_size_ratios":r.get("sample_size_ratios")}
        if e["status"]!="completed_representative_preflight_only":
            reason=str(e.get("reason","")).replace(str(work),"<work>").replace(str(ROOT),"<repo>")
            compact.update(failure_category=e.get("failure_category"),reason=reason[:500])
        line="IGATA_DUCKDB_SHARD_PREFLIGHT "+json.dumps(compact,separators=(",",":"))
        if len(line.encode())>4096:
            e.update(status="preflight_unaccepted",reason="compact receipt exceeded bound")
            put(logs/"final-receipt.json",e)
            compact={"status":e["status"],"reason":e["reason"],"final_receipt_sha256":digest(logs/"final-receipt.json")}
            line="IGATA_DUCKDB_SHARD_PREFLIGHT "+json.dumps(compact,separators=(",",":"))
        print(line,flush=True)
    return int(e["status"]!="completed_representative_preflight_only")
if __name__=="__main__":raise SystemExit(main())
