//! Assemble total, single-use scalar expressions within a basic block.
//! Any potential trap, observable effect or control transfer is a barrier.
//! Maximum nesting is bounded independently of guest expression depth.
use std::fmt::{self, Display, Write};
use wasmparser::Operator::{self, *};

enum Value {
    Slot(usize),
    Bits(u64),
    Term(String),
}

impl Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Slot(i) => write!(f, "x[{i}]"),
            Self::Bits(bits) => write!(f, "{bits}u64"),
            Self::Term(text) => f.write_str(text),
        }
    }
}

impl Value {
    fn assign(&self, out: &mut String, dst: usize) -> fmt::Result {
        if !matches!(self, Self::Slot(src) if *src == dst) {
            writeln!(out, "x[{dst}]={self};")?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Expressions {
    pending: Vec<(usize, Value)>,
    ops: usize,
}

impl Expressions {
    fn take(&mut self, slot: usize) -> Value {
        if let Some((i, value)) = self.pending.pop() {
            debug_assert_eq!(slot, i);
            value
        } else {
            Value::Slot(slot)
        }
    }

    pub fn flush(&mut self, out: &mut String) -> fmt::Result {
        // Materialize bottom-up. A deferred term can read locals and
        // registers at or above its own result slot, never below it.
        for (dst, value) in self.pending.drain(..) {
            value.assign(out, dst)?;
        }
        self.ops = 0;
        Ok(())
    }

    pub fn emit(
        &mut self,
        out: &mut String,
        op: &Operator<'_>,
        tag: u8,
        h: usize,
        wide: bool,
    ) -> Result<bool, fmt::Error> {
        if self.ops == 16 {
            self.flush(out)?;
        }
        self.ops += 1;
        // The folding pass may have replaced an operator, so dispatch on
        // its rewritten variant before consulting the original byte.
        match *op {
            Nop => {}
            I32Const { value } => self.pending.push((h, Value::Bits(value as u32 as u64))),
            I64Const { value } => self.pending.push((h, Value::Bits(value as u64))),
            LocalGet { local_index } if !wide => {
                self.pending.push((h, Value::Slot(local_index as usize)));
            }
            Drop if !self.pending.is_empty() => {
                self.take(h - 1);
            }
            LocalSet { local_index } if !wide => {
                let value = self.take(h - 1);
                // An older expression may still read the destination local.
                self.flush(out)?;
                value.assign(out, local_index as usize)?;
            }
            _ if matches!(tag, 0x45 | 0x50) => {
                let value = self.take(h - 1);
                let ty = if tag == 0x45 { "u32" } else { "u64" };
                self.pending
                    .push((h - 1, Value::Term(format!("({value} as {ty}==0) as u64"))));
            }
            _ if matches!(tag,0x46..=0x4f|0x51..=0x5a|0x6a..=0x6c|0x71..=0x78|0x7c..=0x7e|0x83..=0x8a) =>
            {
                let rhs = self.take(h - 1);
                let lhs = self.take(h - 2);
                let text = binary(tag, lhs, rhs);
                self.pending.push((h - 2, Value::Term(text)));
            }
            _ => {
                self.flush(out)?;
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn binary(tag: u8, lhs: Value, rhs: Value) -> String {
    if tag <= 0x5a {
        let (width, op) = if tag < 0x51 {
            (32, tag - 0x46)
        } else {
            (64, tag - 0x51)
        };
        let sign = if op >= 2 && op.is_multiple_of(2) {
            "i"
        } else {
            "u"
        };
        let cmp = ["==", "!=", "<", "<=", ">", ">="];
        let relation = match op {
            0 | 1 => cmp[op as usize],
            2 | 3 => cmp[2],
            4 | 5 => cmp[4],
            6 | 7 => cmp[3],
            _ => cmp[5],
        };
        return format!("(({lhs} as {sign}{width}){relation}({rhs} as {sign}{width})) as u64");
    }
    let (kind, op) = if tag >= 0x7c {
        ("u64", tag - 0x7c)
    } else {
        ("u32", tag - 0x6a)
    };
    let method = match op {
        0 => "wrapping_add",
        1 => "wrapping_sub",
        2 => "wrapping_mul",
        7..=9 => {
            let operator = ["&", "|", "^"][(op - 7) as usize];
            return format!("(({lhs}{operator}{rhs}) as {kind}) as u64");
        }
        10 => "wrapping_shl",
        11 => {
            let signed = if kind == "u32" { "i32" } else { "i64" };
            return format!("({lhs} as {signed}).wrapping_shr({rhs} as u32) as {kind} as u64");
        }
        12 => "wrapping_shr",
        13 => "rotate_left",
        14 => "rotate_right",
        _ => unreachable!("only total integer operations can be deferred"),
    };
    let rhs_type = if op >= 10 { "u32" } else { kind };
    format!("({lhs} as {kind}).{method}({rhs} as {rhs_type}) as u64")
}
