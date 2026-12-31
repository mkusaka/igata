//! Bounded initialization-only host services for the pinned DuckDB-Wasm
//! browser reference. This is not a general Emscripten or Embind runtime.
//! Register the types observed by the fixture; do not implement unobserved
//! object conversion, dependency callbacks, external IO or JS execution.

use std::collections::BTreeMap;

const MAX_NAME: usize = 4096;
const MAX_TYPES: usize = 1024;
pub const PROGRAM: &[u8] = b"./this.program";
pub const ENVIRONMENT: &[(&str, &str)] = &[
    ("USER", "web_user"),
    ("LOGNAME", "web_user"),
    ("PATH", "/"),
    ("PWD", "/"),
    ("HOME", "/home/web_user"),
    ("LANG", "C.UTF-8"),
    ("_", "./this.program"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Hook {
    Void,
    Bool,
    Integer,
    BigInt,
    Float,
    StdString,
    WideString,
    EmVal,
    MemoryView,
    ProgramName,
}

impl Hook {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "_embind_register_void" => Self::Void,
            "_embind_register_bool" => Self::Bool,
            "_embind_register_integer" => Self::Integer,
            "_embind_register_bigint" => Self::BigInt,
            "_embind_register_float" => Self::Float,
            "_embind_register_std_string" => Self::StdString,
            "_embind_register_std_wstring" => Self::WideString,
            "_embind_register_emval" => Self::EmVal,
            "_embind_register_memory_view" => Self::MemoryView,
            "_emscripten_get_progname" => Self::ProgramName,
            _ => return None,
        })
    }

    /// The pinned core module declares all parameters as i32, no results.
    pub fn arity(self) -> usize {
        match self {
            Self::Void | Self::StdString | Self::ProgramName => 2,
            Self::Bool => 4,
            Self::Integer => 5,
            Self::BigInt => 7,
            Self::Float | Self::WideString | Self::MemoryView => 3,
            Self::EmVal => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitError {
    UnknownImport,
    Arguments,
    Bounds,
    DuplicateType,
    TypeLimit,
    CountOverflow,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WireType {
    Void,
    Bool {
        true_bits: u32,
        false_bits: u32,
    },
    Integer {
        width: u32,
        min_bits: u32,
        max_bits: u32,
    },
    Float {
        width: u32,
    },
    StdString,
    WideString {
        width: u32,
    },
    EmVal,
    MemoryView {
        array_kind: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registered {
    /// Latin-1 bytes in the guest's NUL-terminated type name. No host path
    /// resolution or character conversion is used by this metadata.
    pub name: Vec<u8>,
    pub kind: WireType,
}

#[derive(Default)]
pub struct InitHost {
    types: BTreeMap<u32, Registered>,
    calls: BTreeMap<Hook, usize>,
}

fn name(memory: &[u8], pointer: u32) -> Result<Vec<u8>, InitError> {
    let tail = memory.get(pointer as usize..).ok_or(InitError::Bounds)?;
    let limited = &tail[..tail.len().min(MAX_NAME + 1)];
    let len = limited
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(InitError::Bounds)?;
    Ok(limited[..len].to_vec())
}

fn program_name(memory: &mut [u8], pointer: u32, size: u32) -> Result<(), InitError> {
    // The source browser helper takes a signed i32 byte limit and does
    // not write for a nonpositive length. The program name is fixed ASCII
    // in this reference, so byte truncation does not split UTF-8.
    let size = size as i32;
    if size <= 0 {
        return Ok(());
    }
    let n = PROGRAM.len().min(size as usize - 1);
    let start = pointer as usize;
    let end = start.checked_add(n + 1).ok_or(InitError::Bounds)?;
    let output = memory.get_mut(start..end).ok_or(InitError::Bounds)?;
    output[..n].copy_from_slice(&PROGRAM[..n]);
    output[n] = 0;
    Ok(())
}

impl InitHost {
    pub fn call_count(&self, hook: Hook) -> usize {
        self.calls.get(&hook).copied().unwrap_or_default()
    }

    pub fn registration(&self, id: u32) -> Option<&Registered> {
        self.types.get(&id)
    }

    pub fn type_count(&self) -> usize {
        self.types.len()
    }

    pub fn call(&mut self, name: &str, args: &[u64], memory: &mut [u8]) -> Result<(), InitError> {
        let hook = Hook::from_name(name).ok_or(InitError::UnknownImport)?;
        if args.len() != hook.arity() {
            return Err(InitError::Arguments);
        }
        // The generated ABI zero-extends i32 slots. Reject higher bits.
        let a = args
            .iter()
            .copied()
            .map(|v| u32::try_from(v).map_err(|_| InitError::Arguments))
            .collect::<Result<Vec<_>, _>>()?;
        let count = self
            .call_count(hook)
            .checked_add(1)
            .ok_or(InitError::CountOverflow)?;
        match hook {
            Hook::ProgramName => program_name(memory, a[0], a[1])?,
            // The pinned browser's register-bigint hook performs no
            // registration. Record it separately; no generic bigint wire
            // conversion support is implied.
            Hook::BigInt => {}
            _ => self.register(hook, &a, memory)?,
        }
        self.calls.insert(hook, count);
        Ok(())
    }

    fn register(&mut self, hook: Hook, a: &[u32], memory: &[u8]) -> Result<(), InitError> {
        let id = a[0];
        if id == 0 {
            return Err(InitError::Arguments);
        }
        let (name, kind) = match hook {
            Hook::Void => (name(memory, a[1])?, WireType::Void),
            Hook::Bool => (
                name(memory, a[1])?,
                WireType::Bool {
                    true_bits: a[2],
                    false_bits: a[3],
                },
            ),
            Hook::Integer if matches!(a[2], 1 | 2 | 4) => (
                name(memory, a[1])?,
                WireType::Integer {
                    width: a[2],
                    min_bits: a[3],
                    max_bits: a[4],
                },
            ),
            Hook::Float if matches!(a[2], 4 | 8) => {
                (name(memory, a[1])?, WireType::Float { width: a[2] })
            }
            Hook::StdString => (name(memory, a[1])?, WireType::StdString),
            Hook::WideString if matches!(a[1], 2 | 4) => {
                (name(memory, a[2])?, WireType::WideString { width: a[1] })
            }
            Hook::EmVal => (b"emscripten::val".to_vec(), WireType::EmVal),
            Hook::MemoryView if a[1] < 8 => (
                name(memory, a[2])?,
                WireType::MemoryView { array_kind: a[1] },
            ),
            _ => return Err(InitError::Arguments),
        };
        if self.types.contains_key(&id) {
            // The browser memory-view registration explicitly ignores
            // duplicate registrations. All other type registrations reject.
            return if hook == Hook::MemoryView {
                Ok(())
            } else {
                Err(InitError::DuplicateType)
            };
        }
        if self.types.len() >= MAX_TYPES {
            return Err(InitError::TypeLimit);
        }
        self.types.insert(id, Registered { name, kind });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_only_known_bounded_metadata() {
        let mut memory = b"\0void\0bool\0int\0float\0str\0wide\0view\0other\0".to_vec();
        let mut host = InitHost::default();
        host.call("_embind_register_void", &[11, 1], &mut memory)
            .unwrap();
        host.call("_embind_register_bool", &[12, 6, 1, 0], &mut memory)
            .unwrap();
        host.call(
            "_embind_register_integer",
            &[13, 11, 4, 0, u32::MAX.into()],
            &mut memory,
        )
        .unwrap();
        host.call("_embind_register_float", &[14, 15, 8], &mut memory)
            .unwrap();
        host.call("_embind_register_std_string", &[15, 21], &mut memory)
            .unwrap();
        host.call("_embind_register_std_wstring", &[16, 2, 25], &mut memory)
            .unwrap();
        host.call("_embind_register_emval", &[17], &mut memory)
            .unwrap();
        host.call("_embind_register_memory_view", &[18, 0, 30], &mut memory)
            .unwrap();
        host.call("_embind_register_memory_view", &[18, 7, 35], &mut memory)
            .unwrap();
        host.call(
            "_embind_register_bigint",
            &[19, 99, 8, 0, 1, 2, 3],
            &mut memory,
        )
        .unwrap();
        assert_eq!(host.type_count(), 8);
        assert_eq!(
            host.registration(13).unwrap(),
            &Registered {
                name: b"int".to_vec(),
                kind: WireType::Integer {
                    width: 4,
                    min_bits: 0,
                    max_bits: u32::MAX
                },
            }
        );
        assert_eq!(
            host.registration(18).unwrap().kind,
            WireType::MemoryView { array_kind: 0 }
        );
        assert!(host.registration(19).is_none());
        assert_eq!(host.call_count(Hook::MemoryView), 2);
        assert_eq!(host.call_count(Hook::BigInt), 1);
        assert_eq!(
            host.call("_embind_register_void", &[11, 1], &mut memory),
            Err(InitError::DuplicateType)
        );
        assert_eq!(host.call_count(Hook::Void), 1);
    }

    #[test]
    fn malformed_or_unrecognized_calls_fail_without_registration() {
        let mut host = InitHost::default();
        let mut memory = vec![b'x'; MAX_NAME + 1];
        assert_eq!(
            host.call("_embind_register_void", &[3, 0], &mut memory),
            Err(InitError::Bounds)
        );
        memory[1] = 0;
        for (args, error) in [
            (vec![0, 0], InitError::Arguments),
            (vec![3, u64::MAX], InitError::Arguments),
            (vec![3, u32::MAX.into()], InitError::Bounds),
            (vec![3], InitError::Arguments),
        ] {
            assert_eq!(
                host.call("_embind_register_void", &args, &mut memory),
                Err(error)
            );
        }
        assert_eq!(
            host.call("_embind_register_float", &[4, 0, 1], &mut memory),
            Err(InitError::Arguments)
        );
        assert_eq!(
            host.call("_embind_register_memory_view", &[4, 8, 0], &mut memory),
            Err(InitError::Arguments)
        );
        assert_eq!(
            host.call("unknown", &[], &mut memory),
            Err(InitError::UnknownImport)
        );
        assert_eq!(host.type_count(), 0);
        assert_eq!(host.call_count(Hook::Void), 0);
    }

    #[test]
    fn bounded_program_name_never_partially_writes_on_failure() {
        let mut host = InitHost::default();
        let mut memory = [0x55; 32];
        host.call("_emscripten_get_progname", &[3, 5], &mut memory)
            .unwrap();
        assert_eq!(&memory[..8], b"UUU./th\0");
        let before = memory;
        host.call(
            "_emscripten_get_progname",
            &[u32::MAX.into(), 0],
            &mut memory,
        )
        .unwrap();
        host.call(
            "_emscripten_get_progname",
            &[u32::MAX.into(), u32::MAX.into()],
            &mut memory,
        )
        .unwrap();
        assert_eq!(before, memory);
        assert_eq!(
            host.call("_emscripten_get_progname", &[31, 3], &mut memory),
            Err(InitError::Bounds)
        );
        assert_eq!(before, memory);
    }
}
