"""Read-only allocated-byte inventory of job-owned scratch, never follows links."""
import os,pathlib,stat

STABLE='1.101.0-x86_64-unknown-linux-gnu'
BETA='beta-2026-12-22-x86_64-unknown-linux-gnu'
CATEGORIES=('stable-rust','beta-rust','rust-downloads','rust-temp','rust-other','cargo-home','kani-cli','kani-home','bundle','temp','other')
def category(parts):
    if not parts:return 'other'
    a=parts[0]
    if a=='rustup':
        if len(parts)>=3 and parts[1]=='toolchains':
            return 'stable-rust' if parts[2]==STABLE else 'beta-rust' if parts[2]==BETA else 'rust-other'
        return 'rust-downloads' if len(parts)>1 and parts[1]=='downloads' else 'rust-temp' if len(parts)>1 and parts[1]=='tmp' else 'rust-other'
    return {'cargo-home':'cargo-home','kani-cli':'kani-cli','kani-home':'kani-home','kani-bundle.tar.gz':'bundle','tmp':'temp'}.get(a,'other')

def snapshot(root):
    seen=set();components={c:{'allocated_bytes':0,'logical_bytes':0,'unique_inodes':0,'symlinks':0} for c in CATEGORIES};missing=0
    def visit(path,parts):
        nonlocal missing
        try:s=path.lstat()
        except FileNotFoundError:missing+=1;return
        inode=(s.st_dev,s.st_ino)
        if inode in seen:return
        seen.add(inode);row=components[category(parts)];row['allocated_bytes']+=s.st_blocks*512;row['logical_bytes']+=s.st_size;row['unique_inodes']+=1
        if stat.S_ISLNK(s.st_mode):row['symlinks']+=1;return
        if stat.S_ISDIR(s.st_mode):
            try:
                with os.scandir(path) as entries:names=sorted(e.name for e in entries)
            except FileNotFoundError:missing+=1;return
            for name in names:visit(path/name,parts+(name,))
    visit(root,())
    return {'components':components,'complete':missing==0,'transient_missing':missing,'unique_inodes':len(seen),'total_allocated_bytes':sum(v['allocated_bytes'] for v in components.values()),'total_logical_bytes':sum(v['logical_bytes'] for v in components.values())}


def oom_counters():
    line=next(x for x in pathlib.Path('/proc/self/cgroup').read_text().splitlines() if x.startswith('0::'))
    base=pathlib.Path('/sys/fs/cgroup').resolve();cp=(base/line[3:].lstrip('/')).resolve();assert cp.is_relative_to(base)
    counters=dict((k,int(v)) for k,v in (l.split() for l in (cp/'memory.events').read_text().splitlines()))
    return {k:counters[k] for k in ('oom','oom_kill')}
