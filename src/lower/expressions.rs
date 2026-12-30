//! Assemble total, single-use scalar expressions within a basic block.
//! Any potential trap, observable effect or control transfer is a barrier.
//! Maximum nesting is bounded independently of guest expression depth.
use std::fmt::{self, Display, Write};
use wasmparser::Operator::{self, *};

enum Value {
    Slot(usize),
    Word(usize),
    Bits(u64),
    Term(String),
    Choice(String),
    WordChoice(String),
}

impl Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Slot(i) => write!(f, "x[{i}]"),
            Self::Word(i) => write!(f, "(x[{i}] as u32 as u64)"),
            Self::Bits(bits) => write!(f, "{bits}u64"),
            // A complete branch or assignment RHS needs no grouping.
            Self::WordChoice(text) if !f.alternate() => write!(f, "(({text}) as u32 as u64)"),
            Self::WordChoice(text) => write!(f, "({text}) as u32 as u64"),
            Self::Choice(text) if !f.alternate() => write!(f, "({text})"),
            Self::Term(text) | Self::Choice(text) => f.write_str(text),
        }
    }
}

impl Value {
    fn assign(&self, out: &mut String, dst: usize) -> fmt::Result {
        if let Self::Word(src) = self {
            return writeln!(out, "x[{dst}]=x[{src}] as u32 as u64;");
        }
        if !matches!(self, Self::Slot(src) if *src == dst) {
            writeln!(out, "x[{dst}]={self:#};")?;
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
            Select | TypedSelect { .. } if !wide => {
                let condition = self.take(h - 1);
                let otherwise = self.take(h - 2);
                let then = self.take(h - 3);
                let value = match condition {
                    Value::Bits(n) if n as u32 == 0 => otherwise,
                    Value::Bits(_) => then,
                    _ if matches!((&then, &otherwise), (Value::Slot(a), Value::Slot(b)) if a == b) => {
                        then
                    }
                    _ => Value::Choice(format!(
                        "if {condition} as u32 != 0 {{{then:#}}} else {{{otherwise:#}}}"
                    )),
                };
                self.pending.push((h - 3, value));
            }
            LocalTee { local_index } if !wide => {
                let value = self.take(h - 1);
                self.flush(out)?;
                value.assign(out, local_index as usize)?;
                // The local now holds precisely the tee result. A subsequent
                // mutation flushes this alias before overwriting the local.
                self.pending
                    .push((h - 1, Value::Slot(local_index as usize)));
            }
            LocalSet { local_index } if !wide => {
                let value = self.take(h - 1);
                // An older expression may still read the destination local.
                self.flush(out)?;
                value.assign(out, local_index as usize)?;
            }
            _ if matches!(tag,0x45|0x50|0x67..=0x69|0x79..=0x7b|0xa7|0xac|0xad|0xbc..=0xc4) => {
                let value = self.take(h - 1);
                self.pending.push((h - 1, unary(tag, value)));
            }
            // Division is a barrier unless a literal divisor excludes
            // division by zero and signed division of MIN by minus one.
            _ if matches!(tag,0x6d..=0x70|0x7f..=0x82)
                && matches!(self.pending.last(), Some((_,Value::Bits(n))) if safe_divisor(tag,*n)) =>
            {
                let rhs = self.take(h - 1);
                let lhs = self.take(h - 2);
                if let Some(value) = reduce(tag, &lhs, &rhs) {
                    self.pending.push((h - 2, value.resolve(lhs, rhs)));
                    return Ok(true);
                }
                let kind = if tag <= 0x70 { "u32" } else { "u64" };
                let ty = if tag.is_multiple_of(2) {
                    kind
                } else if tag <= 0x70 {
                    "i32"
                } else {
                    "i64"
                };
                let method = if matches!(tag, 0x6d | 0x6e | 0x7f | 0x80) {
                    "wrapping_div"
                } else {
                    "wrapping_rem"
                };
                self.pending.push((
                    h - 2,
                    Value::Term(format!(
                        "({lhs} as {ty}).{method}({rhs} as {ty}) as {kind} as u64"
                    )),
                ));
            }
            _ if matches!(tag,0x46..=0x4f|0x51..=0x5a|0x6a..=0x6c|0x71..=0x78|0x7c..=0x7e|0x83..=0x8a) =>
            {
                let rhs = self.take(h - 1);
                let lhs = self.take(h - 2);
                let value = match reduce(tag, &lhs, &rhs) {
                    Some(rule) => rule.resolve(lhs, rhs),
                    None => Value::Term(binary(tag, lhs, rhs)),
                };
                self.pending.push((h - 2, value));
            }
            _ => {
                self.flush(out)?;
                return Ok(false);
            }
        }
        Ok(true)
    }
}

// Only total expressions are pending. A discarded operand may have been
// computed by a trapping instruction, but that instruction is already
// materialized. Keep the original slot and charge for every guest op.
enum Reduction {
    Constant(u64),
    Pass { right: bool, word: bool },
}
impl Reduction {
    fn resolve(self, lhs: Value, rhs: Value) -> Value {
        match self {
            Self::Constant(n) => Value::Bits(n),
            Self::Pass { right, word } => {
                let v = if right { rhs } else { lhs };
                // Untyped invoke callers can supply nonzero upper bits.
                // Terms producing i32 already truncate to the low word.
                match v {
                    Value::Slot(i) if word => Value::Word(i),
                    Value::Choice(text) if word => Value::WordChoice(text),
                    Value::Bits(n) if word => Value::Bits(n as u32 as u64),
                    _ => v,
                }
            }
        }
    }
}

fn reduce(tag: u8, lhs: &Value, rhs: &Value) -> Option<Reduction> {
    use Reduction::*;
    if let (Value::Bits(a), Value::Bits(b)) = (lhs, rhs) {
        return crate::binary(tag, *a, *b).ok().map(Constant);
    }
    let same =
        matches!((lhs,rhs),(Value::Slot(a),Value::Slot(b))|(Value::Word(a),Value::Word(b)) if a==b);
    if tag <= 0x5a {
        let op = tag - if tag < 0x51 { 0x46 } else { 0x51 };
        if same {
            return Some(Constant(u64::from(matches!(op, 0 | 6..=9))));
        }
        // Compare variable against the minimum or maximum representable
        // value. Mirror the comparison when the literal is on the left.
        let (n, op) = match (lhs, rhs) {
            (_, Value::Bits(n)) => (*n, op),
            (Value::Bits(n), _) => (*n, [0, 1, 4, 5, 2, 3, 8, 9, 6, 7][op as usize]),
            _ => return None,
        };
        let mask = if tag < 0x51 {
            u32::MAX as u64
        } else {
            u64::MAX
        };
        let min = if op.is_multiple_of(2) {
            (mask >> 1) + 1
        } else {
            0
        };
        let max = min ^ mask;
        return match op {
            2 | 3 if n & mask == min => Some(Constant(0)),
            4 | 5 if n & mask == max => Some(Constant(0)),
            6 | 7 if n & mask == max => Some(Constant(1)),
            8 | 9 if n & mask == min => Some(Constant(1)),
            _ => None,
        };
    }
    let word = tag < 0x7c;
    let op = tag - if word { 0x6a } else { 0x7c };
    let mask = if word { u32::MAX as u64 } else { u64::MAX };
    let pass = |right| Some(Pass { right, word });
    if same {
        return match op {
            1 | 9 => Some(Constant(0)),
            7 | 8 => pass(false),
            _ => None,
        };
    }
    let (n, left) = match (lhs, rhs) {
        (_, Value::Bits(n)) => (*n & mask, false),
        (Value::Bits(n), _) => (*n & mask, true),
        _ => return None,
    };
    match op {
        0 | 8 | 9 if n == 0 => pass(left),
        1 if !left && n == 0 => pass(false),
        2 | 7 if n == 0 => Some(Constant(0)),
        2 if n == 1 => pass(left),
        3 | 4 if !left && n == 1 => pass(false),
        5 | 6 if !left && (n == 1 || op == 5 && n == mask) => Some(Constant(0)),
        7 if n == mask => pass(left),
        8 if n == mask => Some(Constant(mask)),
        10..=14 if !left && n & (if word { 31 } else { 63 }) == 0 => pass(false),
        10..=14 if left && n == 0 => Some(Constant(0)),
        _ => None,
    }
}

fn safe_divisor(tag: u8, n: u64) -> bool {
    if tag <= 0x70 {
        n as u32 != 0 && !(tag == 0x6d && n as u32 == u32::MAX)
    } else {
        n != 0 && !(tag == 0x7f && n == u64::MAX)
    }
}

fn unary(tag: u8, value: Value) -> Value {
    Value::Term(match tag {
        0x45 | 0x50 => {
            let ty = if tag == 0x45 { "u32" } else { "u64" };
            format!("({value} as {ty}==0) as u64")
        }
        0x67..=0x69 | 0x79..=0x7b => {
            let (ty, kind) = if tag < 0x79 {
                ("u32", tag - 0x67)
            } else {
                ("u64", tag - 0x79)
            };
            let method = ["leading_zeros", "trailing_zeros", "count_ones"][kind as usize];
            format!("({value} as {ty}).{method}() as u64")
        }
        0xa7 | 0xad | 0xbc | 0xbe => format!("{value} as u32 as u64"),
        0xac | 0xc4 => format!("{value} as i32 as u64"),
        0xbd | 0xbf => return value,
        0xc0 => format!("{value} as i8 as u32 as u64"),
        0xc1 => format!("{value} as i16 as u32 as u64"),
        0xc2 => format!("{value} as i8 as u64"),
        0xc3 => format!("{value} as i16 as u64"),
        _ => unreachable!("only total integer operations can be deferred"),
    })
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
        let relation = ["==", "!=", "<", "<", ">", ">", "<=", "<=", ">=", ">="][op as usize];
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
