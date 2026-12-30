//! Text specialization of the flexible-vector draft for a 128-bit target.
//! Reuse Wasm SIMD for identical operations. The remaining operations use
//! typed WAT helper signatures and direct Rust for each statically known lane.
use super::*;
#[path = "flex_types.rs"]
pub(super) mod lanes;
use wast::lexer::{Lexer, TokenKind};

#[derive(Clone)]
pub struct Site {
    op: String,
    bits: usize,
    params: usize,
}
fn lower(name: &str, op: &str, helpers: &mut Vec<(Site, String)>, prefix: &str) -> Res<String> {
    let w: usize = name.get(1..).ok_or("invalid vector type")?.parse()?;
    if !matches!(name, "i8" | "i16" | "i32" | "i64" | "f32" | "f64") {
        return Err("unknown vector type".into());
    }
    let n = 128 / w;
    let simd = format!("{name}x{n}");
    let scalar = if w < 32 { "i32" } else { name };
    let integer = name.starts_with('i');
    // Limit this fallback to the draft matrix. Converting every unknown
    // spelling to a SIMD instruction would also admit operations like
    // vec.f32.narrow_s or vec.i8.popcnt with unrelated signatures.
    let valid = match op {
        "" | "length" | "splat" | "extract_lane_imm_s" | "extract_lane_imm_u"
        | "replace_lane_imm" | "extract_lane_s" | "extract_lane_u" | "replace_lane"
        | "extract_lane_mod_s" | "extract_lane_mod_u" | "replace_lane_mod" | "lshl" | "lshr"
        | "concat_lower_lower" | "concat_lower_upper" | "concat_upper_lower"
        | "concat_upper_upper" | "concat_even" | "concat_odd" | "oddeven" | "load" | "store"
        | "neg" | "abs" | "add" | "sub" | "mul" | "eq" | "ne" => true,
        "reverse" => w > 8,
        "dup_odd" | "extract_lane_imm" | "extract_lane" | "extract_lane_mod" => w >= 32,
        "and" | "or" | "xor" | "not" | "andnot" | "bitselect" => w == 8,
        "widen_high_s" | "widen_high_u" | "widen_low_s" | "widen_low_u" | "any_true"
        | "all_true" => integer && w < 64,
        "narrow_s" | "narrow_u" => integer && w > 8,
        "lt_u" | "le_u" | "gt_u" | "ge_u" | "lt_s" | "le_s" | "gt_s" | "ge_s" | "min_u"
        | "max_u" | "min_s" | "max_s" | "avgr_u" | "add_sat_s" | "add_sat_u" | "sub_sat_s"
        | "sub_sat_u" | "shl" | "shr_s" | "shr_u" => integer,
        "lt" | "le" | "gt" | "ge" | "convert_s" | "div" | "sqrt" | "pmin" | "pmax" => !integer,
        _ => false,
    };
    if !valid {
        return Err(format!("unknown flexible vector operation vec.{name}.{op}").into());
    }
    let ordinary = match op {
        "" => "v128".into(),
        "length" => format!("i32.const {n}"),
        "load" | "store" | "and" | "or" | "xor" | "not" | "andnot" | "bitselect" | "any_true" => {
            format!("v128.{op}")
        }
        "replace_lane_imm" => format!("{simd}.replace_lane"),
        "extract_lane_imm" | "extract_lane_imm_s" | "extract_lane_imm_u" => {
            let suffix = if w >= 32 {
                ""
            } else if op.ends_with("_s") {
                "_s"
            } else {
                "_u"
            };
            format!("{simd}.extract_lane{suffix}")
        }
        "convert_s" if name == "f32" => "f32x4.convert_i32x4_s".into(),
        "widen_high_s" | "widen_high_u" | "widen_low_s" | "widen_low_u" if w < 64 => format!(
            "i{}x{}.extend_{}_{}_{}",
            w * 2,
            n / 2,
            if op.contains("low") { "low" } else { "high" },
            simd,
            &op[op.len() - 1..]
        ),
        "narrow_s" | "narrow_u" if matches!(w, 16 | 32) => format!(
            "i{}x{}.narrow_{}_{}",
            w / 2,
            n * 2,
            simd,
            &op[op.len() - 1..]
        ),
        _ => {
            let (p, r, count) = match op {
                "extract_lane" | "extract_lane_u" | "extract_lane_s" | "extract_lane_mod"
                | "extract_lane_mod_u" | "extract_lane_mod_s" => {
                    ("v128 i32".to_string(), scalar, 2)
                }
                "replace_lane" | "replace_lane_mod" => (format!("v128 i32 {scalar}"), "v128", 3),
                "lshl" | "lshr" => ("v128 i32".into(), "v128", 2),
                "reverse" | "dup_odd" => ("v128".into(), "v128", 1),
                "convert_s" if name == "f64" => ("v128".into(), "v128", 1),
                "concat_lower_lower" | "concat_lower_upper" | "concat_upper_lower"
                | "concat_upper_upper" | "concat_even" | "concat_odd" | "oddeven" => {
                    ("v128 v128".into(), "v128", 2)
                }
                "mul" if name == "i8" => ("v128 v128".into(), "v128", 2),
                "avgr_u" | "add_sat_s" | "sub_sat_s" | "add_sat_u" | "sub_sat_u"
                    if matches!(name, "i32" | "i64") =>
                {
                    ("v128 v128".into(), "v128", 2)
                }
                "lt_u" | "le_u" | "gt_u" | "ge_u" | "min_u" | "min_s" | "max_u" | "max_s"
                | "narrow_s" | "narrow_u"
                    if name == "i64" =>
                {
                    ("v128 v128".into(), "v128", 2)
                }
                _ => return Ok(format!("{simd}.{op}")),
            };
            let i = helpers.len();
            helpers.push((
                Site {
                    op: op.into(),
                    bits: w,
                    params: count,
                },
                format!("(func {prefix}{i} (param {p}) (result {r}) unreachable)"),
            ));
            format!("call {prefix}{i}")
        }
    };
    Ok(ordinary)
}
pub fn encode(text: &str, globals: &mut string_text::Globals) -> Res<(Vec<u8>, constructors::Map)> {
    if !text.contains("vec.") {
        return super::string_text::encode(text, globals);
    }
    let mut input = String::new();
    let mut end = 0;
    let mut helpers = vec![];
    let mut prefix = "$__igata_flex".to_owned();
    while text.contains(&prefix) {
        prefix.push('_')
    }
    for token in Lexer::new(text).iter(0) {
        let t = token?;
        let word = t.src(text);
        if let Some(v) = word.strip_prefix("vec.") {
            let (name, op) = v.split_once('.').unwrap_or((v, ""));
            input.push_str(&lower(name, op, &mut helpers, &prefix)?);
        } else {
            if t.kind == TokenKind::RParen {
                end = input.len()
            }
            input.push_str(word);
        }
    }
    let mut extra = String::new();
    for (_, helper) in &helpers {
        extra.push_str(helper)
    }
    input.insert_str(end, &extra);
    let (bytes, mut map) = super::string_text::encode(&input, globals)?;
    let mut copy = bytes.clone();
    super::half_lower::decode(&mut copy)?;
    let (m, _) = parse(&copy)?;
    lanes::check(text, &m, &copy)?;
    let first = m
        .funcs
        .len()
        .checked_sub(helpers.len() + map.len())
        .ok_or("invalid flexible vector helpers")?;
    for (i, (site, _)) in helpers.into_iter().enumerate() {
        map.insert((first + i) as u32, constructors::Constructor::vector(site));
    }
    Ok((bytes, map))
}
impl Site {
    pub fn emit(&self, h: usize, out: &mut String) -> Res<()> {
        let i = h - self.params;
        let j = i + 1;
        let w = self.bits;
        let n = 128 / w;
        let op = self.op.as_str();
        let mask = (1u128 << w) - 1;
        // Splitting a 128-bit vector in half selects the two existing
        // register banks directly, without any intermediate lane loop.
        if op.starts_with("concat_lower_") || op.starts_with("concat_upper_") {
            if op.starts_with("concat_upper_") {
                write!(out, "x[{i}]=hi[{i}];")?;
            }
            let bank = if op.ends_with("_upper") { "hi" } else { "x" };
            write!(out, "hi[{i}]={bank}[{j}];")?;
            return Ok(());
        }
        if op == "oddeven" {
            let odd = (1..n).step_by(2).fold(0u128, |m, l| m | (mask << (l * w)));
            for (bank, select) in [("x", odd as u64), ("hi", (odd >> 64) as u64)] {
                if select == 0 {
                    write!(out, "{bank}[{i}]={bank}[{j}];")?;
                } else if select != u64::MAX {
                    write!(
                        out,
                        "{bank}[{i}]=({bank}[{i}]&{select})|({bank}[{j}]&{});",
                        !select
                    )?;
                }
            }
            return Ok(());
        }
        write!(out, "{{let a=combine(x[{i}],hi[{i}]);")?;
        if op.starts_with("extract") || op.starts_with("replace") {
            write!(out, "let k=x[{j}] as u32;")?;
            if op.contains("_mod") {
                write!(out, "let k=k%{n};")?
            } else {
                write!(out, "if k>={n}{{return Err(Trap::Unreachable)}}")?
            }
            if op.starts_with("extract") {
                write!(out, "let v=(a>>(k*{w}))&{mask}u128;")?;
                if op.ends_with("_s") && w < 32 {
                    write!(out, "x[{i}]=v as i{w} as u32 as u64;")?
                } else {
                    write!(out, "x[{i}]=v as u64;")?
                }
                out.push('}');
                return Ok(());
            }
            write!(
                out,
                "let v=(a&!({mask}u128<<(k*{w})))|(((x[{}] as u128)&{mask})<<(k*{w}));",
                j + 1
            )?;
        } else if matches!(op, "lshl" | "lshr") {
            write!(
                out,
                "let v=a.checked_{}((x[{j}] as u32).saturating_mul({w})).unwrap_or(0);",
                &op[1..]
            )?;
        } else {
            if self.params >= 2 {
                write!(out, "let b=combine(x[{j}],hi[{j}]);")?;
            }
            let narrow = op.starts_with("narrow");
            let width = if narrow { 32 } else { w };
            write!(out, "let mut v=0u128;for l in 0..{}usize{{", 128 / width)?;
            let lane = |v: &str, k: &str| format!("(({v}>>(({k})*{w}))as u{w})");
            let x = lane("a", "l");
            let y = lane("b", "l");
            let expr = match op {
                "mul" => format!("{x}.wrapping_mul({})", &y[1..y.len() - 1]),
                "avgr_u" => format!("({x} as u128+{y} as u128+1)>>1"),
                "convert_s" => format!("({x} as i64 as f64).to_bits()"),
                "reverse" => lane("a", &format!("{}-l", n - 1)),
                "dup_odd" => lane("a", "l|1"),
                "concat_even" | "concat_odd" => lane(
                    &format!("(if l<{}{{a}}else{{b}})", n / 2),
                    &format!("l%{}*2+{}", n / 2, usize::from(op == "concat_odd")),
                ),
                "narrow_s" | "narrow_u" => {
                    let t = lane("(if l<2{a}else{b})", "l%2");
                    if op == "narrow_s" {
                        format!("({t} as i64).clamp(i32::MIN as i64,i32::MAX as i64)")
                    } else {
                        format!("({t} as i64).clamp(0,u32::MAX as i64)")
                    }
                }
                _ => {
                    let f = match op.split('_').next().unwrap() {
                        "min" => "min",
                        "max" => "max",
                        "add" => "saturating_add",
                        "sub" => "saturating_sub",
                        cmp => {
                            let c = match cmp {
                                "lt" => "<",
                                "le" => "<=",
                                "gt" => ">",
                                "ge" => ">=",
                                _ => return Err("invalid vector op".into()),
                            };
                            write!(
                                out,
                                "if {x}{c}{y}{{v|={mask}u128<<(l*{w});}}}}x[{i}]=v as u64;hi[{i}]=(v>>64)as u64;}}"
                            )?;
                            return Ok(());
                        }
                    };
                    let ty = if op.ends_with("_s") { "i" } else { "u" };
                    format!("({x} as {ty}{w}).{f}({y} as {ty}{w})")
                }
            };
            write!(out, "v|=(({expr}) as u{width} as u128)<<(l*{width});}}")?;
        }
        write!(out, "x[{i}]=v as u64;hi[{i}]=(v>>64)as u64;}}")?;
        Ok(())
    }
}
