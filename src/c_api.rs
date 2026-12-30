//! Generate a separate static library adapter for a closed core module.
//! The compiler and guest never receive pointers into a native caller.
use super::{Res, output::Output};
use std::{fmt::Write, path::Path};
use wasmparser::{Parser, Payload, ValType};

pub fn generate(input: &Path, out: &Path) -> Result<(), String> {
    super::emit_inner(input, out, &super::Options::default(), true)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn literal(bytes: &[u8]) -> String {
    let mut s = String::from("\"");
    for byte in bytes {
        write!(s, "\\x{byte:02x}").unwrap();
    }
    s.push('"');
    s
}

fn types(values: &[ValType]) -> Res<String> {
    if values.len() > 64 {
        return Err("C adapter supports up to 64 parameters and 64 results".into());
    }
    let mut codes = vec![];
    for ty in values {
        codes.push(match ty {
            ValType::I32 => 0,
            ValType::I64 => 1,
            ValType::F32 => 2,
            ValType::F64 => 3,
            ValType::V128 => 4,
            _ => return Err("C adapter requires numeric export types".into()),
        })
    }
    Ok(literal(&codes))
}

pub(super) struct Adapter {
    descriptors: String,
    functions: String,
}

impl Adapter {
    pub(super) fn new(m: &super::Module, bytes: &[u8]) -> Res<Self> {
        for payload in Parser::new(0).parse_all(bytes) {
            if let Payload::ImportSection(section) = payload?
                && section.count() != 0
            {
                return Err("C adapter requires a module without imports".into());
            }
        }

        if m.exports.is_empty() {
            return Err("expected an exported function".into());
        }
        let mut descriptors = String::new();
        let mut functions = String::from("static FUNCTIONS:&[(&str,usize,usize,bool)]=&[\n");
        for (name, index) in &m.exports {
            let ty = m.sig(*index);
            let p = ty.params().len();
            let r = ty.results().len();
            let vector =
                ty.params().contains(&ValType::V128) || ty.results().contains(&ValType::V128);
            writeln!(functions, "({name:?},{p},{r},{vector}),")?;
            writeln!(
                descriptors,
                "    {{{}, {}, {}, {}, {}, {}}},",
                literal(name.as_bytes()),
                name.len(),
                types(ty.params())?,
                p,
                types(ty.results())?,
                r
            )?;
        }
        functions.push_str("];\n");
        Ok(Self {
            descriptors,
            functions,
        })
    }
    pub(super) fn stage(self, out: &Path, files: &mut Output) -> Res<()> {
        let Self {
            descriptors,
            functions,
        } = self;
        let dir = out.join("capi");
        files.put(
            &dir.join("Cargo.toml"),
            r#"[package]
name = "igata-c-api"
version = "0.1.0"
edition = "2024"

[workspace]

[lib]
crate-type = ["staticlib"]

[dependencies]
igata-guest = { path = ".." }
"#,
        )?;
        files.put(
            &dir.join("src/lib.rs"),
            format!("{}\n{functions}", include_str!("c_api/adapter.in")),
        )?;
        files.put(
            &dir.join("igata.h"),
            include_str!("c_api/igata.h").replace("/* signatures */", &descriptors),
        )?;
        files.put(&dir.join("igata.hpp"), include_str!("c_api/igata.hpp"))?;
        Ok(())
    }
}
