// Capability-based WASI Preview 1 host. Guest pointers never escape a call.
use super::{Host, Trap};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    sync::Arc,
};

type Sys<T> = Result<T, u32>;
const BADF: u32 = 8;
const EXIST: u32 = 20;
const FAULT: u32 = 21;
const INVAL: u32 = 28;
const IO: u32 = 29;
const MFILE: u32 = 33;
const NOENT: u32 = 44;
const NOSPC: u32 = 51;
const NOSYS: u32 = 52;
const NOTDIR: u32 = 54;
const SPIPE: u32 = 70;
const NOTCAPABLE: u32 = 76;
const READ: u64 = 1 << 1;
const SEEK: u64 = 1 << 2;
const TELL: u64 = 1 << 5;
const WRITE: u64 = 1 << 6;
const STAT: u64 = 1 << 21;
const RESIZE: u64 = 1 << 22;
const FILE_RIGHTS: u64 =
    READ | SEEK | TELL | WRITE | STAT | RESIZE | 1 | 8 | 16 | 128 | 256 | (1 << 27);
const POLL: u64 = 1 << 27;
const OPEN: u64 = 1 << 13;
const LIST: u64 = 1 << 14;
const PATH_STAT: u64 = 1 << 18;
const DIR_READ: u64 = OPEN | LIST | PATH_STAT | STAT;
const DIR_WRITE: u64 =
    (1 << 9) | (1 << 10) | (1 << 16) | (1 << 17) | (1 << 19) | (1 << 25) | (1 << 26);
const MAX_PATH: usize = 4096;
const MAX_IOV: u32 = 1024;
const MAX_IO: usize = 16 * 1024 * 1024;
const MAX_ENTRIES: usize = 1024;

fn range(mem: &[u8], ptr: u32, len: usize) -> Sys<Range<usize>> {
    let start = ptr as usize;
    let end = start
        .checked_add(len)
        .filter(|&end| end <= mem.len())
        .ok_or(FAULT)?;
    Ok(start..end)
}

fn put(mem: &mut [u8], ptr: u32, bytes: &[u8]) -> Sys<()> {
    let r = range(mem, ptr, bytes.len())?;
    mem[r].copy_from_slice(bytes);
    Ok(())
}

fn vectors(mem: &[u8], ptr: u32, count: u32) -> Sys<(Vec<Range<usize>>, usize)> {
    if count > MAX_IOV {
        return Err(INVAL);
    }
    let descriptors = &mem[range(mem, ptr, count as usize * 8)?];
    let mut spans = Vec::with_capacity(count as usize);
    let mut total = 0usize;
    for v in descriptors.as_chunks::<8>().0 {
        let addr = u32::from_le_bytes([v[0], v[1], v[2], v[3]]);
        let len = u32::from_le_bytes([v[4], v[5], v[6], v[7]]) as usize;
        total = total
            .checked_add(len)
            .filter(|&n| n <= MAX_IO)
            .ok_or(INVAL)?;
        spans.push(range(mem, addr, len)?);
    }
    Ok((spans, total))
}

fn strings(mem: &mut [u8], list: &[String], ptr: u32, buf: u32, sizes: bool) -> Sys<()> {
    let n = list
        .iter()
        .try_fold(0usize, |acc, s| acc.checked_add(s.len())?.checked_add(1))
        .ok_or(INVAL)?;
    let bytes = u32::try_from(n).map_err(|_| INVAL)?;
    let count = u32::try_from(list.len()).map_err(|_| INVAL)?;
    if sizes {
        range(mem, buf, 4)?;
        put(mem, ptr, &count.to_le_bytes())?;
        return put(mem, buf, &bytes.to_le_bytes());
    }
    let offsets = range(mem, ptr, list.len().checked_mul(4).ok_or(INVAL)?)?;
    range(mem, buf, n)?;
    let mut pos = buf as usize;
    for (slot, s) in offsets.step_by(4).zip(list) {
        mem[slot..slot + 4].copy_from_slice(&(pos as u32).to_le_bytes());
        mem[pos..pos + s.len()].copy_from_slice(s.as_bytes());
        pos += s.len();
        mem[pos] = 0;
        pos += 1;
    }
    Ok(())
}

fn path(name: &str) -> Sys<&str> {
    let name = name.trim_start_matches("./");
    if name.len() > MAX_PATH
        || name.contains(['\0', '\\'])
        || name.split('/').any(|p| matches!(p, "" | "." | ".."))
    {
        return Err(NOTCAPABLE);
    }
    Ok(name)
}

// Detach only the affected buffer. Reserve before discarding shared data so
// allocation failure leaves the checkpoint and the active branch intact.
fn private_bytes(shared: &mut Arc<Vec<u8>>, wanted: usize) -> Sys<&mut Vec<u8>> {
    if Arc::strong_count(shared) > 1 {
        let mut copy = Vec::new();
        copy.try_reserve_exact(wanted).map_err(|_| NOSPC)?;
        copy.extend_from_slice(&shared[..wanted.min(shared.len())]);
        *shared = Arc::new(copy);
    }
    Arc::get_mut(shared).ok_or(IO)
}

#[derive(Clone)]
struct File {
    bytes: Arc<Vec<u8>>,
    writable: bool,
}

#[derive(Clone)]
struct Open {
    name: String,
    pos: u64,
    rights: u64,
    flags: u16,
    directory: bool,
    inherit: u64,
}

/// A bounded, in-memory host. No inherited streams, environment, clocks, entropy or paths.
/// Descriptor 3 denotes a virtual preopen only when explicitly enabled.
#[derive(Clone)]
pub struct Wasi {
    args: Vec<String>,
    env: Vec<String>,
    stdin: Arc<Vec<u8>>,
    consumed: usize,
    stdout: Arc<Vec<u8>>,
    stderr: Arc<Vec<u8>>,
    stream_open: [bool; 3],
    rights_mask: [u64; 4],
    inherit_mask: u64,
    dirs: BTreeSet<String>,
    output_limit: usize,
    fs_limit: usize,
    fs_size: usize,
    preopen: bool,
    create: bool,
    files: BTreeMap<String, File>,
    handles: BTreeMap<u32, Open>,
    clock: Option<fn(u32) -> Option<u64>>,
    random: Option<fn(&mut [u8]) -> bool>,
}

impl Default for Wasi {
    fn default() -> Self {
        Self {
            args: Vec::new(),
            env: Vec::new(),
            stdin: Arc::default(),
            consumed: 0,
            stdout: Arc::default(),
            stderr: Arc::default(),
            stream_open: [true; 3],
            rights_mask: [u64::MAX; 4],
            inherit_mask: u64::MAX,
            dirs: BTreeSet::new(),
            output_limit: 1024 * 1024,
            fs_limit: 16 * 1024 * 1024,
            fs_size: 0,
            preopen: false,
            create: false,
            files: BTreeMap::new(),
            handles: BTreeMap::new(),
            clock: None,
            random: None,
        }
    }
}

impl Wasi {
    pub fn builder() -> Self {
        Self::default()
    }
    pub fn arg(mut self, value: impl Into<String>) -> Self {
        self.args.push(value.into());
        self
    }
    pub fn env(mut self, key: &str, value: &str) -> Self {
        self.env.push(format!("{key}={value}"));
        self
    }
    pub fn stdin(mut self, data: impl Into<Vec<u8>>) -> Self {
        self.stdin = Arc::new(data.into());
        self.consumed = 0;
        self
    }
    pub fn output_limit(mut self, bytes: usize) -> Self {
        self.output_limit = bytes;
        self
    }
    pub fn stdout(&self) -> &[u8] {
        &self.stdout
    }
    pub fn stderr(&self) -> &[u8] {
        &self.stderr
    }
    /// Enable file creation under the virtual root. Existing read-only files stay immutable.
    pub fn scratch(mut self, bytes: usize) -> Self {
        self.fs_limit = bytes;
        self.create = true;
        self.preopen = true;
        self
    }
    fn reserve_mount<'a>(&mut self, name: &'a str) -> Sys<&'a str> {
        let name = path(name)?;
        if self.files.contains_key(name) || self.dirs.contains(name) {
            return Err(EXIST);
        }
        for (i, _) in name.match_indices('/') {
            if self.files.contains_key(&name[..i]) {
                return Err(NOTDIR);
            }
            self.dirs.insert(name[..i].into());
        }
        if self.files.len() + self.dirs.len() >= MAX_ENTRIES {
            return Err(NOSPC);
        }
        Ok(name)
    }
    /// Add an empty virtual directory, creating missing parents.
    pub fn mount_directory(mut self, name: &str) -> Sys<Self> {
        let name = self.reserve_mount(name)?;
        self.dirs.insert(name.into());
        self.preopen = true;
        Ok(self)
    }
    /// Expose a host-supplied snapshot, never a live host path.
    pub fn mount_readonly(mut self, name: &str, data: impl Into<Vec<u8>>) -> Sys<Self> {
        let name = self.reserve_mount(name)?;
        let bytes = data.into();
        self.fs_size = self
            .fs_size
            .checked_add(bytes.len())
            .filter(|&s| s <= self.fs_limit)
            .ok_or(NOSPC)?;
        self.files.insert(
            name.into(),
            File {
                bytes: Arc::new(bytes),
                writable: false,
            },
        );
        self.preopen = true;
        Ok(self)
    }
    pub fn file(&self, name: &str) -> Option<&[u8]> {
        self.files.get(name).map(|f| f.bytes.as_slice())
    }
    /// Callback receives the clock id and returns nanoseconds, or None for an unavailable clock.
    pub fn clock(mut self, get: fn(u32) -> Option<u64>) -> Self {
        self.clock = Some(get);
        self
    }
    /// The callback must fill the entire buffer on success. There is no pseudo-random fallback.
    pub fn random(mut self, fill: fn(&mut [u8]) -> bool) -> Self {
        self.random = Some(fill);
        self
    }
    pub fn build(self) -> Self {
        self
    }

    fn rights(&self, fd: u32) -> Sys<(u8, u16, u64, u64)> {
        match fd {
            0..=2 if self.stream_open[fd as usize] => Ok((
                2,
                0,
                (POLL | STAT | if fd == 0 { READ } else { WRITE }) & self.rights_mask[fd as usize],
                0,
            )),
            3 if self.preopen => {
                let dir = DIR_READ | if self.create { DIR_WRITE } else { 0 };
                let files = if self.create {
                    FILE_RIGHTS
                } else {
                    FILE_RIGHTS & !(WRITE | RESIZE | 256)
                };
                Ok((
                    3,
                    0,
                    dir & self.rights_mask[3],
                    (dir | files) & self.inherit_mask,
                ))
            }
            _ => self
                .handles
                .get(&fd)
                .map(|h| {
                    (
                        if h.directory { 3 } else { 4 },
                        h.flags,
                        h.rights,
                        h.inherit,
                    )
                })
                .ok_or(BADF),
        }
    }

    fn require(&self, fd: u32, need: u64) -> Sys<()> {
        if self.rights(fd)?.2 & need != need {
            return Err(NOTCAPABLE);
        }
        Ok(())
    }

    fn dir(&self, fd: u32) -> Sys<&str> {
        if fd == 3 && self.preopen {
            return Ok("");
        }
        let h = self.handles.get(&fd).ok_or(BADF)?;
        if !h.directory {
            return Err(NOTDIR);
        }
        Ok(&h.name)
    }

    fn resolve(&self, fd: u32, mem: &[u8], ptr: u32, len: u32) -> Sys<String> {
        let base = self.dir(fd)?;
        if len as usize > MAX_PATH {
            return Err(INVAL);
        }
        let raw = std::str::from_utf8(&mem[range(mem, ptr, len as usize)?]).map_err(|_| INVAL)?;
        if matches!(raw, "." | "./") {
            return Ok(base.to_owned());
        }
        let name = path(raw)?;
        let key = if base.is_empty() {
            name.into()
        } else {
            format!("{base}/{name}")
        };
        if key.len() > MAX_PATH {
            return Err(INVAL);
        }
        if let Some((parent, _)) = key.rsplit_once('/')
            && !self.dirs.contains(parent)
        {
            return Err(if self.files.contains_key(parent) {
                NOTDIR
            } else {
                NOENT
            });
        }
        Ok(key)
    }

    fn readdir(&self, mem: &mut [u8], a: &[u64]) -> Sys<()> {
        let fd = a[0] as u32;
        self.require(fd, LIST)?;
        let dir = self.dir(fd)?;
        let out = a[4] as u32;
        range(mem, out, 4)?;
        let dst = range(mem, a[1] as u32, a[2] as u32 as usize)?;
        let mut used = 0;
        let mut index = 0u64;
        for (name, kind) in self
            .dirs
            .iter()
            .map(|d| (d, 3u8))
            .chain(self.files.keys().map(|f| (f, 4)))
        {
            let Some(entry) = (if dir.is_empty() {
                Some(name.as_str())
            } else {
                name.strip_prefix(dir).and_then(|s| s.strip_prefix('/'))
            }) else {
                continue;
            };
            if entry.contains('/') {
                continue;
            }
            index += 1;
            if index <= a[3] {
                continue;
            }
            let mut header = [0; 24];
            header[..8].copy_from_slice(&index.to_le_bytes());
            header[16..20].copy_from_slice(&(entry.len() as u32).to_le_bytes());
            header[20] = kind;
            for part in [header.as_slice(), entry.as_bytes()] {
                let n = part.len().min(dst.len() - used);
                let start = dst.start + used;
                mem[start..start + n].copy_from_slice(&part[..n]);
                used += n;
            }
            if used == dst.len() {
                break;
            }
        }
        put(mem, out, &(used as u32).to_le_bytes())
    }

    fn poll(&self, mem: &mut [u8], a: &[u64]) -> Sys<()> {
        let count = a[2] as u32;
        if count == 0 || count > MAX_IOV {
            return Err(INVAL);
        }
        let input = range(mem, a[0] as u32, count as usize * 48)?;
        let output = range(mem, a[1] as u32, count as usize * 32)?;
        let out = a[3] as u32;
        range(mem, out, 4)?;
        // Stage all events before writes, since subscriptions can alias the output.
        let mut events = Vec::with_capacity(output.len());
        for sub in mem[input].as_chunks::<48>().0 {
            let mut ev = [0u8; 32];
            ev[..8].copy_from_slice(&sub[..8]);
            ev[10] = sub[8];
            let id = u32::from_le_bytes([sub[16], sub[17], sub[18], sub[19]]);
            let status = match sub[8] {
                0 => {
                    let timeout = u64::from_le_bytes(sub[24..32].try_into().map_err(|_| INVAL)?);
                    let flags = u16::from_le_bytes([sub[40], sub[41]]);
                    if flags > 1 {
                        return Err(INVAL);
                    }
                    match self.clock.and_then(|f| f(id)) {
                        None => Err(NOTCAPABLE),
                        Some(now) if timeout == 0 || (flags == 1 && now >= timeout) => Ok(0),
                        Some(_) => continue,
                    }
                }
                k @ 1..=2 => {
                    let read = k == 1;
                    self.require(id, POLL | if read { READ } else { WRITE })
                        .map(|()| {
                            if id == 0 {
                                (self.stdin.len() - self.consumed) as u64
                            } else if id <= 2 {
                                self.output_limit
                                    .saturating_sub(self.stdout.len() + self.stderr.len())
                                    as u64
                            } else if read {
                                self.handles
                                    .get(&id)
                                    .and_then(|h| {
                                        self.files
                                            .get(&h.name)
                                            .map(|f| (f.bytes.len() as u64).saturating_sub(h.pos))
                                    })
                                    .unwrap_or(0)
                            } else {
                                self.fs_limit.saturating_sub(self.fs_size) as u64
                            }
                        })
                }
                _ => return Err(INVAL),
            };
            match status {
                Ok(n) => ev[16..24].copy_from_slice(&n.to_le_bytes()),
                Err(e) => ev[8..10].copy_from_slice(&(e as u16).to_le_bytes()),
            }
            events.extend_from_slice(&ev);
        }
        if events.is_empty() {
            return Err(6);
        }
        mem[output.start..output.start + events.len()].copy_from_slice(&events);
        put(mem, out, &((events.len() / 32) as u32).to_le_bytes())
    }

    fn resize(&mut self, name: &str, len: u64) -> Sys<()> {
        let f = self.files.get_mut(name).ok_or(BADF)?;
        if !f.writable {
            return Err(NOTCAPABLE);
        }
        let len = usize::try_from(len).map_err(|_| NOSPC)?;
        let new_size = (self.fs_size - f.bytes.len())
            .checked_add(len)
            .filter(|&s| s <= self.fs_limit)
            .ok_or(NOSPC)?;
        if len == f.bytes.len() {
            return Ok(());
        }
        let bytes = private_bytes(&mut f.bytes, len)?;
        bytes
            .try_reserve_exact(len.saturating_sub(bytes.len()))
            .map_err(|_| NOSPC)?;
        bytes.resize(len, 0);
        if bytes.capacity() > len.saturating_mul(2) {
            // A succession of truncate-and-grow operations across different files
            // must not retain a full scratch budget in each allocation.
            bytes.shrink_to_fit();
        }
        self.fs_size = new_size;
        Ok(())
    }

    fn open(&mut self, mem: &mut [u8], a: &[u64]) -> Sys<()> {
        let parent = a[0] as u32;
        self.require(parent, OPEN)?;
        let name = self.resolve(parent, mem, a[2] as u32, a[3] as u32)?;
        let (of, rights, flags, out) = (a[4], a[5], a[7], a[8] as u32);
        range(mem, out, 4)?;
        if a[1] & !1 != 0 || of & !15 != 0 || flags & !31 != 0 {
            return Err(INVAL);
        }
        if self.handles.len() >= MAX_ENTRIES {
            return Err(MFILE);
        }
        if (rights | a[6]) & !self.rights(parent)?.3 != 0 {
            return Err(NOTCAPABLE);
        }
        if of & 1 != 0 {
            self.require(parent, 1 << 10)?;
        }
        if of & 8 != 0 {
            self.require(parent, 1 << 19)?;
        }
        let directory = name.is_empty() || self.dirs.contains(&name);
        // wasi-libc requests inherited file and directory rights together
        // before it knows the descriptor type. The parent check above must
        // still reject requests outside the capability. Narrow the descriptor
        // to this object's operations, leaving inheritance to directories.
        let rights = rights
            & if directory {
                DIR_READ | DIR_WRITE
            } else {
                FILE_RIGHTS
            };
        if directory {
            if of & 5 == 5 {
                return Err(EXIST);
            }
            if of & 8 != 0 {
                return Err(31);
            }
        } else {
            if of & 2 != 0 {
                return Err(if self.files.contains_key(&name) {
                    NOTDIR
                } else {
                    NOENT
                });
            }
            if let Some(f) = self.files.get(&name) {
                if of & 5 == 5 {
                    return Err(EXIST);
                }
                if !f.writable && (rights & (WRITE | RESIZE | 256) != 0 || of & 8 != 0) {
                    return Err(NOTCAPABLE);
                }
                if of & 8 != 0 {
                    self.resize(&name, 0)?;
                }
            } else {
                if of & 1 == 0 {
                    return Err(NOENT);
                }
                if self.files.len() + self.dirs.len() >= MAX_ENTRIES {
                    return Err(NOSPC);
                }
                self.files.insert(
                    name.clone(),
                    File {
                        bytes: Arc::default(),
                        writable: true,
                    },
                );
            }
        }
        let fd = (4..).find(|i| !self.handles.contains_key(i)).ok_or(MFILE)?;
        self.handles.insert(
            fd,
            Open {
                name,
                pos: 0,
                rights,
                flags: flags as u16,
                directory,
                inherit: if directory { a[6] } else { 0 },
            },
        );
        put(mem, out, &fd.to_le_bytes())
    }

    fn transfer(&mut self, mem: &mut [u8], a: &[u64], write: bool) -> Sys<()> {
        let fd = a[0] as u32;
        let positional = a.len() == 5;
        let out = a[a.len() - 1] as u32;
        range(mem, out, 4)?;
        self.require(fd, if write { WRITE } else { READ })?;
        if positional {
            if fd < 4 {
                return Err(SPIPE);
            }
            self.require(fd, SEEK)?;
        }
        let (spans, total) = vectors(mem, a[1] as u32, a[2] as u32)?;
        let mut done = 0usize;
        if fd == 1 || fd == 2 {
            let remaining = self
                .output_limit
                .saturating_sub(self.stdout.len())
                .saturating_sub(self.stderr.len());
            if total > remaining {
                return Err(NOSPC);
            }
            let sink = if fd == 1 {
                &mut self.stdout
            } else {
                &mut self.stderr
            };
            if total > 0 {
                let sink = private_bytes(sink, sink.len() + total)?;
                sink.try_reserve(total).map_err(|_| NOSPC)?;
                for span in spans {
                    sink.extend_from_slice(&mem[span]);
                }
            }
            done = total;
        } else if write {
            let h = self.handles.get(&fd).ok_or(BADF)?;
            let key = h.name.clone();
            let size = self.files.get(&key).ok_or(BADF)?.bytes.len();
            let base = if positional {
                a[3]
            } else if h.flags & 1 != 0 {
                size as u64
            } else {
                h.pos
            };
            if total > 0 {
                let end = base.checked_add(total as u64).ok_or(NOSPC)?;
                if end > size as u64 {
                    self.resize(&key, end)?;
                }
                let bytes = private_bytes(
                    &mut self.files.get_mut(&key).ok_or(BADF)?.bytes,
                    size.max(end as usize),
                )?;
                for span in spans {
                    let start = base as usize + done;
                    let n = span.len();
                    bytes[start..start + n].copy_from_slice(&mem[span]);
                    done += n;
                }
                if !positional {
                    self.handles.get_mut(&fd).ok_or(BADF)?.pos = end;
                }
            }
        } else {
            let (src, base) = if fd == 0 {
                (&self.stdin, self.consumed as u64)
            } else {
                let h = self.handles.get(&fd).ok_or(BADF)?;
                (
                    &self.files.get(&h.name).ok_or(BADF)?.bytes,
                    if positional { a[3] } else { h.pos },
                )
            };
            let mut tail = &src[base.min(src.len() as u64) as usize..];
            for span in spans {
                let n = span.len().min(tail.len());
                mem[span.start..span.start + n].copy_from_slice(&tail[..n]);
                done += n;
                tail = &tail[n..];
            }
            if fd == 0 {
                self.consumed += done;
            } else if !positional {
                self.handles.get_mut(&fd).ok_or(BADF)?.pos += done as u64;
            }
        }
        put(mem, out, &(done as u32).to_le_bytes())
    }

    fn syscall(&mut self, name: &str, a: &[u64], mem: &mut [u8]) -> Sys<()> {
        let p = |i: usize| a[i] as u32;
        match name {
            "args_sizes_get" | "args_get" => {
                strings(mem, &self.args, p(0), p(1), name == "args_sizes_get")
            }
            "environ_sizes_get" | "environ_get" => {
                strings(mem, &self.env, p(0), p(1), name == "environ_sizes_get")
            }
            "clock_time_get" | "clock_res_get" => {
                range(mem, p(a.len() - 1), 8)?;
                let ns = self.clock.and_then(|f| f(p(0))).ok_or(NOTCAPABLE)?;
                let value = if name == "clock_time_get" { ns } else { 1 };
                put(mem, p(a.len() - 1), &value.to_le_bytes())
            }
            "random_get" => {
                let callback = self.random.ok_or(NOTCAPABLE)?;
                if p(1) as usize > MAX_IO {
                    return Err(INVAL);
                }
                let r = range(mem, p(0), p(1) as usize)?;
                if callback(&mut mem[r]) {
                    Ok(())
                } else {
                    Err(IO)
                }
            }
            "sched_yield" => {
                std::thread::yield_now();
                Ok(())
            }
            "fd_pread" | "fd_read" => self.transfer(mem, a, false),
            "fd_pwrite" | "fd_write" => self.transfer(mem, a, true),
            "fd_close" => {
                match p(0) {
                    fd @ 0..=2 if self.stream_open[fd as usize] => {
                        self.stream_open[fd as usize] = false
                    }
                    3 if self.preopen => self.preopen = false,
                    fd => {
                        self.handles.remove(&fd).ok_or(BADF)?;
                    }
                }
                Ok(())
            }
            "fd_fdstat_get" => {
                let (kind, flags, base, inherit) = self.rights(p(0))?;
                let mut stat = [0; 24];
                stat[0] = kind;
                stat[2..4].copy_from_slice(&flags.to_le_bytes());
                stat[8..16].copy_from_slice(&base.to_le_bytes());
                stat[16..24].copy_from_slice(&inherit.to_le_bytes());
                put(mem, p(1), &stat)
            }
            "fd_fdstat_set_flags" => {
                self.require(p(0), 8)?;
                if a[1] & !31 != 0 {
                    return Err(INVAL);
                }
                self.handles.get_mut(&p(0)).ok_or(BADF)?.flags = a[1] as u16;
                Ok(())
            }
            "fd_fdstat_set_rights" => {
                self.require(p(0), a[1])?;
                if a[2] & !self.rights(p(0))?.3 != 0 {
                    return Err(NOTCAPABLE);
                }
                if p(0) <= 3 {
                    self.rights_mask[p(0) as usize] = a[1];
                    if p(0) == 3 {
                        self.inherit_mask = a[2];
                    }
                } else {
                    let h = self.handles.get_mut(&p(0)).ok_or(BADF)?;
                    h.rights = a[1];
                    h.inherit = a[2];
                }
                Ok(())
            }
            "fd_prestat_get" | "fd_prestat_dir_name" => {
                if p(0) != 3 || !self.preopen {
                    return Err(BADF);
                }
                if name == "fd_prestat_get" {
                    put(mem, p(1), &[0, 0, 0, 0, 1, 0, 0, 0])
                } else if p(2) == 0 {
                    Err(INVAL)
                } else {
                    put(mem, p(1), b"/")
                }
            }
            "fd_seek" | "fd_tell" => {
                let fd = p(0);
                if fd < 4 {
                    self.rights(fd)?;
                    return Err(SPIPE);
                }
                let tell = name == "fd_tell" || (a[1] == 0 && p(2) == 1);
                self.require(fd, if tell { TELL } else { SEEK })?;
                let h = self.handles.get_mut(&fd).ok_or(BADF)?;
                let pos = if tell {
                    h.pos
                } else {
                    let base = match p(2) {
                        0 => 0,
                        1 => h.pos,
                        2 => self.files.get(&h.name).ok_or(BADF)?.bytes.len() as u64,
                        _ => return Err(INVAL),
                    };
                    base.checked_add_signed(a[1] as i64).ok_or(INVAL)?
                };
                put(mem, p(a.len() - 1), &pos.to_le_bytes())?;
                h.pos = pos;
                Ok(())
            }
            "fd_filestat_get" | "path_filestat_get" => {
                let (kind, size) = if name == "fd_filestat_get" {
                    self.require(p(0), STAT)?;
                    let size = self
                        .handles
                        .get(&p(0))
                        .and_then(|h| self.files.get(&h.name))
                        .map_or(0, |f| f.bytes.len());
                    (self.rights(p(0))?.0, size)
                } else {
                    self.require(p(0), PATH_STAT)?;
                    let key = self.resolve(p(0), mem, p(2), p(3))?;
                    if key.is_empty() || self.dirs.contains(&key) {
                        (3, 0)
                    } else {
                        (4, self.files.get(&key).ok_or(NOENT)?.bytes.len())
                    }
                };
                let mut stat = [0; 64];
                stat[16] = kind;
                stat[24] = 1;
                stat[32..40].copy_from_slice(&(size as u64).to_le_bytes());
                put(mem, p(a.len() - 1), &stat)
            }
            "fd_allocate" | "fd_filestat_set_size" => {
                let allocate = name == "fd_allocate";
                self.require(p(0), if allocate { 256 } else { RESIZE })?;
                let key = self.handles.get(&p(0)).ok_or(BADF)?.name.clone();
                let len = if allocate {
                    a[1].checked_add(a[2])
                        .ok_or(NOSPC)?
                        .max(self.files.get(&key).ok_or(BADF)?.bytes.len() as u64)
                } else {
                    a[1]
                };
                self.resize(&key, len)
            }
            "fd_sync" => self.require(p(0), 16),
            "fd_datasync" => self.require(p(0), 1),
            "fd_advise" => self.require(p(0), 128),
            "path_open" => self.open(mem, a),
            "poll_oneoff" => self.poll(mem, a),
            "fd_readdir" => self.readdir(mem, a),
            "path_create_directory" => {
                self.require(p(0), 1 << 9)?;
                let key = self.resolve(p(0), mem, p(1), p(2))?;
                if key.is_empty() || self.files.contains_key(&key) || self.dirs.contains(&key) {
                    return Err(EXIST);
                }
                if self.files.len() + self.dirs.len() >= MAX_ENTRIES {
                    return Err(NOSPC);
                }
                self.dirs.insert(key);
                Ok(())
            }
            "path_remove_directory" => {
                self.require(p(0), 1 << 25)?;
                let key = self.resolve(p(0), mem, p(1), p(2))?;
                if key.is_empty() || self.handles.values().any(|h| h.name == key) {
                    return Err(10);
                }
                if self.files.contains_key(&key) {
                    return Err(NOTDIR);
                }
                let prefix = format!("{key}/");
                if self
                    .dirs
                    .iter()
                    .chain(self.files.keys())
                    .any(|s| s.starts_with(&prefix))
                {
                    return Err(55);
                }
                if !self.dirs.remove(&key) {
                    return Err(NOENT);
                }
                Ok(())
            }
            "path_rename" => {
                self.require(p(0), 1 << 16)?;
                self.require(p(3), 1 << 17)?;
                let old = self.resolve(p(0), mem, p(1), p(2))?;
                let new = self.resolve(p(3), mem, p(4), p(5))?;
                if old.is_empty()
                    || new.is_empty()
                    || self.dirs.contains(&old)
                    || self.dirs.contains(&new)
                {
                    return Err(31);
                }
                if !self.files.get(&old).ok_or(NOENT)?.writable {
                    return Err(NOTCAPABLE);
                }
                if old == new {
                    return Ok(());
                }
                if let Some(f) = self.files.get(&new) {
                    if !f.writable {
                        return Err(NOTCAPABLE);
                    }
                    if self.handles.values().any(|h| h.name == new) {
                        return Err(10);
                    }
                    self.fs_size -= f.bytes.len();
                }
                let file = self.files.remove(&old).ok_or(NOENT)?;
                for h in self.handles.values_mut().filter(|h| h.name == old) {
                    h.name.clone_from(&new);
                }
                self.files.insert(new, file);
                Ok(())
            }
            "path_unlink_file" => {
                self.require(p(0), 1 << 26)?;
                let key = self.resolve(p(0), mem, p(1), p(2))?;
                let file = self.files.get(&key).ok_or(NOENT)?;
                if !file.writable {
                    return Err(NOTCAPABLE);
                }
                if self.handles.values().any(|h| h.name == key) {
                    return Err(10);
                }
                self.fs_size -= file.bytes.len();
                self.files.remove(&key);
                Ok(())
            }
            name if name.starts_with("sock_") => Err(NOTCAPABLE),
            _ => Err(NOSYS),
        }
    }
}

// Preview 1 uses 32-bit pointers. Keep arity and type checks in one table
// so malformed imports cannot cause output, consume input or mutate files.
fn parameters(name: &str) -> Option<&'static [&'static str]> {
    const I: &str = "i32";
    const L: &str = "i64";
    Some(match name {
        "sched_yield" => &[],
        "proc_exit" | "fd_close" | "fd_sync" | "fd_datasync" => &[I],
        "args_get"
        | "args_sizes_get"
        | "environ_get"
        | "environ_sizes_get"
        | "random_get"
        | "clock_res_get"
        | "fd_prestat_get"
        | "fd_fdstat_get"
        | "fd_filestat_get"
        | "fd_tell"
        | "fd_fdstat_set_flags" => &[I, I],
        "fd_filestat_set_size" => &[I, L],
        "fd_prestat_dir_name"
        | "path_create_directory"
        | "path_remove_directory"
        | "path_unlink_file" => &[I, I, I],
        "clock_time_get" => &[I, L, I],
        "fd_allocate" | "fd_fdstat_set_rights" => &[I, L, L],
        "fd_read" | "fd_write" | "poll_oneoff" => &[I, I, I, I],
        "fd_seek" => &[I, L, I, I],
        "fd_advise" => &[I, L, L, I],
        "fd_pread" | "fd_pwrite" | "fd_readdir" => &[I, I, I, L, I],
        "path_filestat_get" => &[I, I, I, I, I],
        "path_rename" => &[I, I, I, I, I, I],
        "path_open" => &[I, I, I, I, I, L, L, I, I],
        // Validate standard but unimplemented Preview 1 imports too.
        // Valid calls still fall through to ENOSYS; no host operation is added.
        // Canonical flattened ABI from wasi-libc's Preview 1 declarations.
        "fd_renumber" => &[I, I],
        "fd_filestat_set_times" => &[I, L, L, I],
        "path_filestat_set_times" => &[I, I, I, I, L, L, I],
        "path_link" => &[I, I, I, I, I, I, I],
        "path_readlink" => &[I, I, I, I, I, I],
        "path_symlink" => &[I, I, I, I, I],
        // Validate even capability-denied Preview 1 imports. These
        // calls never acquire an ambient socket or touch guest memory.
        "sock_accept" => &[I, I, I],
        "sock_recv" => &[I, I, I, I, I, I],
        "sock_send" => &[I, I, I, I, I],
        "sock_shutdown" => &[I, I],
        _ => return None,
    })
}

impl Host for Wasi {
    fn validate_import(
        &self,
        module: &str,
        name: &str,
        params: &[&str],
        results: &[&str],
    ) -> Result<(), Trap> {
        if module == "wasi_snapshot_preview1"
            && let Some(expected) = parameters(name)
        {
            let output: &[&str] = if name == "proc_exit" { &[] } else { &["i32"] };
            if expected != params || output != results {
                return Err(Trap::InvalidArguments);
            }
        }
        Ok(())
    }

    fn call(
        &mut self,
        module: &str,
        name: &str,
        args: &[u64],
        memory: &mut [u8],
    ) -> Result<Vec<u64>, Trap> {
        if module != "wasi_snapshot_preview1" {
            return Err(Trap::UnknownImport);
        }
        if parameters(name).is_some_and(|p| p.len() != args.len()) {
            return Err(Trap::InvalidArguments);
        }
        if name == "proc_exit" {
            return Err(Trap::Exit(args[0] as u32));
        }
        let errno = self.syscall(name, args, memory).err().unwrap_or(0);
        Ok(vec![u64::from(errno)])
    }
}
