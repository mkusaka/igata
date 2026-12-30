//! Extract a stable subset of Clang's JSON AST, preserving unsupported signatures
//! in metadata instead of silently guessing a guest ABI.

use super::{Res, child, compiler, io, json_file};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path, process::Command};

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Config {
    pub headers: Vec<String>,
    pub recipe_relative: bool,
    pub include: Vec<String>,
    pub flags: Vec<String>,
    pub nullable: Vec<String>,
    pub errors: Vec<String>,
    pub resources: BTreeMap<String, String>,
    pub methods: BTreeMap<String, Vec<String>>,
}

pub(super) fn ident(name: &str) -> bool {
    name.as_bytes().first().is_some_and(|x| !x.is_ascii_digit())
        && name.bytes().all(|x| x == b'_' || x.is_ascii_alphanumeric())
}

fn matches(pattern: &str, value: &str) -> bool {
    pattern
        .strip_suffix('*')
        .map_or(pattern == value, |prefix| value.starts_with(prefix))
}

fn type_name(node: &Value) -> &str {
    let ty = node["type"]["qualType"].as_str().unwrap_or("");
    // Clang spells anonymous record types with their absolute file location.
    if ty.contains(" at ") || ty.contains(['/', '\\']) {
        "<anonymous>"
    } else {
        ty
    }
}

fn children(node: &Value) -> impl Iterator<Item = &Value> {
    node["inner"].as_array().into_iter().flatten()
}

fn ty(c: &str) -> Option<&'static str> {
    let c = c.trim().trim_start_matches("const ");
    if c.ends_with('*') || c.contains("(*)") {
        return Some("GuestPtr");
    }
    Some(match c {
        "void" => "()",
        "int" | "signed int" | "long" | "int32_t" | "intptr_t" | "ptrdiff_t" => "i32",
        "unsigned" | "unsigned int" | "unsigned long" | "uint32_t" | "size_t" | "uintptr_t" => {
            "u32"
        }
        "long long" | "int64_t" => "i64",
        "unsigned long long" | "uint64_t" => "u64",
        "char" | "signed char" | "int8_t" => "i8",
        "unsigned char" | "uint8_t" => "u8",
        "short" | "int16_t" => "i16",
        "unsigned short" | "uint16_t" => "u16",
        "float" => "f32",
        "double" => "f64",
        "_Bool" | "bool" => "bool",
        _ => return None,
    })
}

fn extract(node: &Value, cfg: &Config, api: &mut BTreeMap<String, Value>) {
    scoped(node, cfg, api, "");
}

fn scoped(node: &Value, cfg: &Config, api: &mut BTreeMap<String, Value>, scope: &str) {
    let kind = node["kind"].as_str().unwrap_or("");
    if kind == "NamespaceDecl" {
        let Some(name) = node["name"].as_str().filter(|s| ident(s)) else {
            return;
        };
        let inner = format!("{scope}{name}::");
        for nested in children(node) {
            scoped(nested, cfg, api, &inner);
        }
        return;
    }
    if matches!(kind, "TranslationUnitDecl" | "LinkageSpecDecl") {
        for child in children(node) {
            scoped(child, cfg, api, scope);
        }
        return;
    }
    let Some(name) = node["name"].as_str() else {
        return;
    };
    let qualified = format!("{scope}{name}");
    if !ident(name)
        || !cfg
            .include
            .iter()
            .any(|pattern| matches(pattern, &qualified))
        || node["isImplicit"] == true
        || node["storageClass"] == "static"
    {
        return;
    }
    let mut item = json!({"kind": kind, "type": type_name(node)});
    match kind {
        "FunctionDecl" => {
            let params: Vec<_> = children(node)
                .filter(|x| x["kind"] == "ParmVarDecl")
                .map(type_name)
                .collect();
            let ret = type_name(node)
                .split_once('(')
                .map(|(x, _)| x.trim())
                .unwrap_or("");
            item["parameters"] = json!(params);
            item["symbol"] = json!(name);
            item["variadic"] = json!(node["variadic"] == true);
            item["return"] = json!(ret);
            item["callable"] = json!(
                node["variadic"] != true
                    && node["mangledName"]
                        .as_str()
                        .map_or(scope.is_empty(), |n| n == name)
                    && ty(ret).is_some()
                    && params.iter().all(|p| ty(p).is_some_and(|t| t != "()"))
            );
        }
        "EnumDecl" | "RecordDecl" | "CXXRecordDecl" => {
            if kind == "CXXRecordDecl"
                && node["completeDefinition"] != true
                && api.contains_key(&format!("{kind}:{qualified}"))
            {
                return;
            }
            let mut fields = Vec::new();
            let mut access = if node["tagUsed"] == "class" {
                "private"
            } else {
                "public"
            };
            item["tag"] = node["tagUsed"].clone();
            for field in children(node) {
                if field["kind"] == "AccessSpecDecl" {
                    access = field["access"].as_str().unwrap_or("private");
                    continue;
                }
                if field["isImplicit"] == true || !field["name"].is_string() {
                    continue;
                }
                let mut member = json!({"kind":field["kind"], "name":field["name"], "type":type_name(field), "access":access});
                if field["kind"] == "EnumConstantDecl" {
                    member["value"] = children(field)
                        .find_map(|x| x.get("value"))
                        .cloned()
                        .unwrap_or(Value::Null);
                }
                fields.push(member);
            }
            item["members"] = json!(fields);
        }
        "TypedefDecl" | "TypeAliasDecl" => (),
        _ => return,
    }
    let mangled = node["mangledName"]
        .as_str()
        .is_some_and(|symbol| symbol != name);
    let include_signature =
        kind == "FunctionDecl" && item["callable"] != true && (mangled || !scope.is_empty());
    let key = if include_signature {
        format!("{kind}:{qualified}:{}", type_name(node))
    } else {
        format!("{kind}:{qualified}")
    };
    api.insert(key, item);
}

fn rust(api: &BTreeMap<String, Value>, cfg: &Config) -> Res<String> {
    let mut out = String::from(
        r#"//! Guest pointers are offsets in the supplied instance, never native pointers.
use crate::{Host, Instance, Trap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuestPtr(pub u32);

impl GuestPtr {
    pub fn bytes(self, memory: &[u8], len: usize) -> Option<&[u8]> {
        memory.get(self.0 as usize..)?.get(..len)
    }
    pub fn c_str(self, memory: &[u8]) -> Option<&std::ffi::CStr> {
        std::ffi::CStr::from_bytes_until_nul(memory.get(self.0 as usize..)?).ok()
    }
    pub fn write(self, memory: &mut [u8], bytes: &[u8]) -> Option<()> {
        memory.get_mut(self.0 as usize..)?.get_mut(..bytes.len())?.copy_from_slice(bytes);
        Some(())
    }
}

#[derive(Debug)]
pub enum Error {
    Trap(Trap),
    Signature,
    Status(i32),
}

impl From<Trap> for Error {
    fn from(t: Trap) -> Self { Self::Trap(t) }
}

"#,
    );
    let mut types = BTreeMap::new();
    for item in api.values() {
        if item["callable"] != true {
            continue;
        }
        let name = item["symbol"]
            .as_str()
            .filter(|n| ident(n))
            .ok_or("invalid declaration")?;
        if types.contains_key(name) {
            return Err(format!("ambiguous symbol {name}"));
        }
        let mut args = Vec::new();
        let mut params = Vec::new();
        for (idx, c) in item["parameters"]
            .as_array()
            .ok_or("invalid parameters")?
            .iter()
            .enumerate()
        {
            let t = ty(c.as_str().unwrap_or("")).ok_or("unsupported type")?;
            params.push(t);
            args.push(match t {
                "f32" | "f64" => format!("p{idx}.to_bits() as u64"),
                "GuestPtr" => format!("p{idx}.0 as u64"),
                _ => format!("p{idx} as u64"),
            });
        }
        let ret = ty(item["return"].as_str().unwrap_or("")).ok_or("unsupported return type")?;
        let (result, expr) = if cfg.errors.iter().any(|n| n == name) {
            if ret != "i32" {
                return Err(format!("{name} must return a signed status"));
            }
            (
                "()",
                "if v as i32 != 0 { return Err(Error::Status(v as i32)); }".to_string(),
            )
        } else if cfg.nullable.iter().any(|n| n == name) {
            if ret != "GuestPtr" {
                return Err(format!("{name} must return a pointer"));
            }
            (
                "Option<GuestPtr>",
                "(v as u32 != 0).then_some(GuestPtr(v as u32))".into(),
            )
        } else {
            (
                ret,
                match ret {
                    "f32" => "f32::from_bits(v as u32)".into(),
                    "f64" => "f64::from_bits(v)".into(),
                    "GuestPtr" => "GuestPtr(v as u32)".into(),
                    "bool" => "v != 0".into(),
                    "()" => "()".into(),
                    _ => format!("v as {ret}"),
                },
            )
        };
        out.push_str(&format!("pub fn call_{name}<H: Host>(vm: &mut Instance<H>"));
        for (i, t) in params.iter().enumerate() {
            out.push_str(&format!(", p{i}: {t}"));
        }
        out.push_str(&format!(
            ") -> Result<{result}, Error> {{\n    let r = vm.invoke({name:?}, &[{}])?;\n",
            args.join(", ")
        ));
        if ret == "()" {
            out.push_str("    if !r.is_empty() { return Err(Error::Signature); }\n    Ok(())\n}\n");
        } else {
            out.push_str("    let &[v] = r.as_slice() else { return Err(Error::Signature) };\n");
            if result == "()" {
                out.push_str(&format!("    {expr}\n    Ok(())\n}}\n"));
            } else {
                out.push_str(&format!("    Ok({expr})\n}}\n"));
            }
        }
        types.insert(name, (params, result));
    }
    for name in cfg.nullable.iter().chain(&cfg.errors) {
        if !types.contains_key(name.as_str()) {
            return Err(format!("unknown or unsupported annotated function {name}"));
        }
    }
    for name in cfg.methods.keys() {
        if !cfg.resources.contains_key(name) {
            return Err(format!("unknown constructor {name}"));
        }
    }
    let signature = |args: &[&str]| {
        let mut declarations = String::new();
        let mut actual = String::new();
        for (i, t) in args.iter().enumerate() {
            declarations.push_str(&format!(", p{i}: {t}"));
            actual.push_str(&format!(", p{i}"));
        }
        (declarations, actual)
    };
    for (open, close) in &cfg.resources {
        let Some((params, "Option<GuestPtr>")) = types.get(open.as_str()) else {
            return Err(format!("resource {open} needs a nullable constructor"));
        };
        if !matches!(types.get(close.as_str()), Some((a, "()")) if a == &["GuestPtr"]) {
            return Err(format!("resource {open} needs a one-pointer destructor"));
        }
        let (decl, actual) = signature(params);
        let mut methods = String::new();
        let mut seen = std::collections::BTreeSet::new();
        for method in cfg.methods.get(open).into_iter().flatten() {
            let Some((args, result)) = types.get(method.as_str()) else {
                return Err(format!("unknown method {method}"));
            };
            if method == close || !seen.insert(method) || args.first() != Some(&"GuestPtr") {
                return Err(format!("invalid method {method}"));
            }
            let (decl, actual) = signature(&args[1..]);
            methods.push_str(&format!("    pub fn call_{method}(&mut self{decl}) -> Result<{result}, Error> {{ call_{method}(self.vm, self.ptr{actual}) }}\n"));
        }
        out.push_str(&format!(
            r#"
#[allow(non_camel_case_types)]
pub struct Handle_{open}<'a, H: Host> {{
    vm: &'a mut Instance<H>,
    ptr: GuestPtr,
}}
impl<'a, H: Host> Handle_{open}<'a, H> {{
    pub fn new(vm: &'a mut Instance<H>{decl}) -> Result<Option<Self>, Error> {{
        Ok(call_{open}(vm{actual})?.map(|ptr| Self {{ vm, ptr }}))
    }}
{methods}    pub fn with<R>(&mut self, f: impl FnOnce(&mut Instance<H>, GuestPtr) -> R) -> R {{
        f(self.vm, self.ptr)
    }}
}}
impl<H: Host> Drop for Handle_{open}<'_, H> {{
    fn drop(&mut self) {{ let _ = call_{close}(self.vm, self.ptr); }}
}}
"#
        ));
    }
    Ok(out)
}

pub(super) fn generate(cfg: &Config, src: &Path, work: &Path, cxx: bool) -> Res<Value> {
    let mut api = BTreeMap::new();
    for header in &cfg.headers {
        child(src, header)?;
        let result = Command::new(compiler(cxx))
            .current_dir(src)
            .args([
                super::clang_target(),
                "-x",
                if cxx { "c++" } else { "c" },
                "-Xclang",
                "-ast-dump=json",
                "-fsyntax-only",
            ])
            .args(&cfg.flags)
            .arg(header)
            .output()
            .map_err(io)?;
        if !result.status.success() {
            return Err(format!("cannot parse header {header}"));
        }
        let ast: Value = serde_json::from_slice(&result.stdout).map_err(|e| e.to_string())?;
        extract(&ast, cfg, &mut api);
    }
    if !cfg.headers.is_empty() && api.is_empty() {
        return Err("no declarations matched bindings.include".into());
    }
    super::replace(&work.join("bindings.rs"), rust(&api, cfg)?.as_bytes())?;
    let api = json!(api);
    json_file(&work.join("api.json"), &api)?;
    Ok(api)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotate_clang_stubs_without_leaking_source_locations() {
        let cfg = Config {
            include: vec!["api_*".into()],
            nullable: vec!["api_new".into()],
            resources: BTreeMap::from([("api_new".into(), "api_free".into())]),
            ..Default::default()
        };
        let ast = json!({"kind": "TranslationUnitDecl","inner":[
            {"kind":"LinkageSpecDecl","inner":[
                {"kind":"FunctionDecl","name":"api_new","loc":{"file":"private.c"},"type":{"qualType":"Cell *()"}},
                {"kind":"FunctionDecl","name":"api_free","type":{"qualType":"void (Cell *)"},"inner":[
                    {"kind":"ParmVarDecl","type":{"qualType":"Cell *"}}
                ]},
                {"kind":"FunctionDecl","name":"api_variadic","variadic":true,"type":{"qualType":"double (int, ...)"}},
                {"kind":"FunctionDecl","name":"hidden","type":{"qualType":"int (int)"}}
            ]}
        ]});
        let mut api = BTreeMap::new();
        extract(&ast, &cfg, &mut api);
        assert_eq!(api.len(), 3);
        assert!(!json!(api).to_string().contains("private.c"));
        let wrappers = rust(&api, &cfg).unwrap();
        assert!(wrappers.contains("Handle_api_new"));
        assert!(wrappers.contains("call_api_free(self.vm, self.ptr)"));
        assert!(!wrappers.contains("api_variadic"));
    }

    #[test]
    fn namespaces_classes_and_annotated_methods() {
        let cfg = Config {
            include: vec!["sample::*".into(), "api_*".into()],
            nullable: vec!["api_create".into()],
            resources: BTreeMap::from([("api_create".into(), "api_free".into())]),
            methods: BTreeMap::from([("api_create".into(), vec!["api_add".into()])]),
            ..Default::default()
        };
        let ast = json!({"kind":"TranslationUnitDecl","inner":[
            {"kind":"NamespaceDecl","name":"sample","inner":[
                {"kind":"CXXRecordDecl","name":"Cell","tagUsed":"class","completeDefinition":true,"inner":[
                    {"kind":"FieldDecl","name":"x","type":{"qualType":"unsigned int"}},
                    {"kind":"AccessSpecDecl","access":"public"},
                    {"kind":"CXXConstructorDecl","name":"Cell","type":{"qualType":"void (unsigned int)"}},
                    {"kind":"CXXDestructorDecl","name":"~Cell","type":{"qualType":"void ()"}}
                ]},
                {"kind":"TypeAliasDecl","name":"Hidden","type":{"qualType":"(anonymous struct at private.cc:3:4)"}}
            ]},
            {"kind":"LinkageSpecDecl","inner":[
                {"kind":"FunctionDecl","name":"api_create","type":{"qualType":"sample::Cell *(unsigned int)"},"inner":[
                    {"kind":"ParmVarDecl","type":{"qualType":"unsigned int"}}
                ]},
                {"kind":"FunctionDecl","name":"api_free","type":{"qualType":"void (sample::Cell *)"},"inner":[
                    {"kind":"ParmVarDecl","type":{"qualType":"sample::Cell *"}}
                ]},
                {"kind":"FunctionDecl","name":"api_add","type":{"qualType":"void (sample::Cell *, int)"},"inner":[
                    {"kind":"ParmVarDecl","type":{"qualType":"sample::Cell *"}},
                    {"kind":"ParmVarDecl","type":{"qualType":"int"}}
                ]}
            ]}
        ]});
        let mut api = BTreeMap::new();
        extract(&ast, &cfg, &mut api);
        let members = &api["CXXRecordDecl:sample::Cell"]["members"];
        assert_eq!(members[0]["access"], "private");
        assert_eq!(members[1]["access"], "public");
        assert_eq!(members[2]["kind"], "CXXDestructorDecl");
        assert!(!json!(api).to_string().contains("private.cc"));
        let wrappers = rust(&api, &cfg).unwrap();
        assert!(wrappers.contains("call_api_create(vm, p0)"));
        assert!(wrappers.contains("call_api_add(self.vm, self.ptr, p0)"));
        let mut invalid = cfg;
        invalid
            .methods
            .insert("api_create".into(), vec!["api_free".into()]);
        assert!(rust(&api, &invalid).is_err());
    }

    #[test]
    fn tracks_global_cpp_overloads_without_wrapping_mangled_symbols() {
        let cfg = Config {
            include: vec!["api_*".into()],
            ..Default::default()
        };
        let ast = json!({"kind":"TranslationUnitDecl","inner":[
            {"kind":"FunctionDecl","name":"api_calc","mangledName":"_Z8api_calci","type":{"qualType":"int (int)"},
                "inner":[{"kind":"ParmVarDecl","type":{"qualType":"int"}}]},
            {"kind":"FunctionDecl","name":"api_calc","mangledName":"_Z8api_calcd","type":{"qualType":"int (double)"},
                "inner":[{"kind":"ParmVarDecl","type":{"qualType":"double"}}]},
            {"kind":"FunctionDecl","name":"api_c","mangledName":"api_c","type":{"qualType":"int (void)"}}
        ]});
        let mut api = BTreeMap::new();
        extract(&ast, &cfg, &mut api);
        assert_eq!(api.len(), 3);
        assert_eq!(
            api["FunctionDecl:api_calc:int (int)"]["parameters"],
            json!(["int"])
        );
        assert_eq!(
            api["FunctionDecl:api_calc:int (double)"]["parameters"],
            json!(["double"])
        );
        assert_eq!(api["FunctionDecl:api_c"]["callable"], true);
        let wrappers = rust(&api, &cfg).unwrap();
        assert!(!wrappers.contains("call_api_calc"));
        assert!(wrappers.contains("call_api_c"));

        let mut reduced_ast = ast;
        reduced_ast["inner"].as_array_mut().unwrap().remove(0);
        let mut reduced_api = BTreeMap::new();
        extract(&reduced_ast, &cfg, &mut reduced_api);
        api.remove("FunctionDecl:api_calc:int (int)").unwrap();
        assert_eq!(reduced_api, api);
    }

    #[test]
    fn invalid_abi_and_annotations_are_not_guessed() {
        assert_eq!(ty("long double"), None);
        assert_eq!(ty("struct ByValue"), None);
        assert!(!ident("f();"));
        let cfg = Config {
            errors: vec!["missing".into()],
            ..Default::default()
        };
        assert!(rust(&BTreeMap::new(), &cfg).is_err());
    }
}
