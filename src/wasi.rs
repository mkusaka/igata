// Capability-based WASI Preview 1 host. Guest pointers never escape a call.
use super::{Host, Trap};
use std::{collections::BTreeMap, ops::Range};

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

#[derive(Clone)]
struct File {
    bytes: Vec<u8>,
    writable: bool,
}

#[derive(Clone)]
struct Open {
    name: String,
    pos: u64,
    rights: u64,
    flags: u16,
}

/// A bounded, in-memory host. No inherited streams, environment, clocks, entropy or paths.
/// Descriptor 3 denotes a virtual preopen only when explicitly enabled.
#[derive(Clone)]
pub struct Wasi {
    args: Vec<String>,
    env: Vec<String>,
    stdin: Vec<u8>,
    consumed: usize,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    stream_open: [bool; 3],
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
            stdin: Vec::new(),
            consumed: 0,
            stdout: Vec::new(),
            stderr: Vec::new(),
            stream_open: [true; 3],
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
        self.stdin = data.into();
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
    /// Expose a host-supplied snapshot, never a live host path.
    pub fn mount_readonly(mut self, name: &str, data: impl Into<Vec<u8>>) -> Sys<Self> {
        let name = path(name)?;
        if self.files.contains_key(name) {
            return Err(EXIST);
        }
        if self.files.len() >= MAX_ENTRIES {
            return Err(NOSPC);
        }
        let bytes = data.into();
        self.fs_size = self
            .fs_size
            .checked_add(bytes.len())
            .filter(|&s| s <= self.fs_limit)
            .ok_or(NOSPC)?;
        self.files.insert(
            name.into(),
            File {
                bytes,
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
            0..=2 if self.stream_open[fd as usize] => {
                Ok((2, 0, STAT | if fd == 0 { READ } else { WRITE }, 0))
            }
            3 if self.preopen => Ok((
                3,
                0,
                STAT | (1 << 13)
                    | (1 << 18)
                    | if self.create {
                        (1 << 10) | (1 << 19) | (1 << 26)
                    } else {
                        0
                    },
                if self.create {
                    FILE_RIGHTS
                } else {
                    FILE_RIGHTS & !(WRITE | RESIZE | 256)
                },
            )),
            _ => self
                .handles
                .get(&fd)
                .map(|h| (4, h.flags, h.rights, 0))
                .ok_or(BADF),
        }
    }

    fn require(&self, fd: u32, need: u64) -> Sys<()> {
        if self.rights(fd)?.2 & need != need {
            return Err(NOTCAPABLE);
        }
        Ok(())
    }

    fn resolve<'a>(&self, fd: u32, mem: &'a [u8], ptr: u32, len: u32) -> Sys<&'a str> {
        if fd != 3 || !self.preopen {
            return Err(BADF);
        }
        if len as usize > MAX_PATH {
            return Err(INVAL);
        }
        let name = std::str::from_utf8(&mem[range(mem, ptr, len as usize)?]).map_err(|_| INVAL)?;
        path(name)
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
        f.bytes
            .try_reserve_exact(len.saturating_sub(f.bytes.len()))
            .map_err(|_| NOSPC)?;
        f.bytes.resize(len, 0);
        self.fs_size = new_size;
        Ok(())
    }

    fn open(&mut self, mem: &mut [u8], a: &[u64]) -> Sys<()> {
        let name = self
            .resolve(a[0] as u32, mem, a[2] as u32, a[3] as u32)?
            .to_owned();
        let (of, rights, flags, out) = (a[4], a[5], a[7], a[8] as u32);
        range(mem, out, 4)?;
        if a[1] & !1 != 0 || of & !15 != 0 || flags & !31 != 0 {
            return Err(INVAL);
        }
        if of & 2 != 0 {
            return Err(NOTDIR);
        }
        if self.handles.len() >= MAX_ENTRIES {
            return Err(MFILE);
        }
        if rights & !FILE_RIGHTS != 0 {
            return Err(NOTCAPABLE);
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
            if !self.create {
                return Err(NOTCAPABLE);
            }
            if self.files.len() >= MAX_ENTRIES {
                return Err(NOSPC);
            }
            self.files.insert(
                name.clone(),
                File {
                    bytes: Vec::new(),
                    writable: true,
                },
            );
        }
        let fd = (4..).find(|i| !self.handles.contains_key(i)).ok_or(MFILE)?;
        self.handles.insert(
            fd,
            Open {
                name,
                pos: 0,
                rights,
                flags: flags as u16,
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
            sink.try_reserve(total).map_err(|_| NOSPC)?;
            for span in spans {
                sink.extend_from_slice(&mem[span]);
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
                let bytes = &mut self.files.get_mut(&key).ok_or(BADF)?.bytes;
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
                if a[2] != 0 {
                    return Err(NOTCAPABLE);
                }
                self.handles.get_mut(&p(0)).ok_or(BADF)?.rights = a[1];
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
                    let key = self.resolve(p(0), mem, p(2), p(3))?;
                    (4, self.files.get(key).ok_or(NOENT)?.bytes.len())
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
            "path_unlink_file" => {
                let key = self.resolve(p(0), mem, p(1), p(2))?;
                let file = self.files.get(key).ok_or(NOENT)?;
                if !file.writable {
                    return Err(NOTCAPABLE);
                }
                if self.handles.values().any(|h| h.name == key) {
                    return Err(10);
                }
                self.fs_size -= file.bytes.len();
                self.files.remove(key);
                Ok(())
            }
            name if name.starts_with("sock_") => Err(NOTCAPABLE),
            _ => Err(NOSYS),
        }
    }
}

impl Host for Wasi {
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
        let arity = match name {
            "sched_yield" => 0,
            "proc_exit" | "fd_close" | "fd_sync" | "fd_datasync" => 1,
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
            | "fd_filestat_set_size"
            | "fd_fdstat_set_flags" => 2,
            "fd_prestat_dir_name"
            | "clock_time_get"
            | "fd_allocate"
            | "path_unlink_file"
            | "fd_fdstat_set_rights" => 3,
            "fd_read" | "fd_write" | "fd_seek" | "fd_advise" => 4,
            "fd_pread" | "fd_pwrite" | "path_filestat_get" => 5,
            "path_open" => 9,
            _ => args.len(),
        };
        if arity != args.len() {
            return Err(Trap::InvalidArguments);
        }
        if name == "proc_exit" {
            return Err(Trap::Exit(args[0] as u32));
        }
        let errno = self.syscall(name, args, memory).err().unwrap_or(0);
        Ok(vec![u64::from(errno)])
    }
}
