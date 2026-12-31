//! Extract a stable subset of Clang's JSON AST, preserving unsupported signatures
//! in metadata instead of silently guessing a guest ABI.

use super::{Res, child, compiler, io, json_file};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{borrow::Cow, collections::BTreeMap, path::Path, process::Command};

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

fn looks_location_bearing(ty: &str) -> bool {
    ty.contains(" at ")
        || ty.contains(['/', '\\'])
        || ty
            .as_bytes()
            .windows(2)
            .any(|pair| pair[0] == b':' && pair[1].is_ascii_digit())
}

// Retain the shape surrounding Clang's "(unnamed at file:line:col)"
// spelling. An unrecognized or partially redacted spelling stays opaque.
fn redact_type(ty: &str) -> Cow<'_, str> {
    if !looks_location_bearing(ty) {
        return Cow::Borrowed(ty);
    }
    let opaque = || Cow::Borrowed("<anonymous>");
    let mut remaining = ty;
    let mut redacted = String::new();
    while let Some((prefix, location)) = remaining.split_once(" at ") {
        let Some((before, description)) = prefix.rsplit_once('(') else {
            return opaque();
        };
        let marker = match description {
            "unnamed" | "anonymous" => "<anonymous>",
            "unnamed struct" | "anonymous struct" => "<anonymous struct>",
            "unnamed union" | "anonymous union" => "<anonymous union>",
            "unnamed class" | "anonymous class" => "<anonymous class>",
            "unnamed enum" | "anonymous enum" => "<anonymous enum>",
            _ => return opaque(),
        };
        let Some((location, after)) = location.split_once(')') else {
            return opaque();
        };
        let mut parts = location.rsplitn(3, ':');
        let is_index = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if !parts.next().is_some_and(is_index)
            || !parts.next().is_some_and(is_index)
            || !parts
                .next()
                .is_some_and(|path| !path.is_empty() && !path.contains('('))
        {
            return opaque();
        }
        redacted.push_str(before);
        redacted.push_str(marker);
        remaining = after;
    }
    redacted.push_str(remaining);
    if looks_location_bearing(&redacted) {
        opaque()
    } else {
        Cow::Owned(redacted)
    }
}

fn type_name(node: &Value) -> Cow<'_, str> {
    redact_type(node["type"]["qualType"].as_str().unwrap_or(""))
}

fn desugared_type(node: &Value) -> Option<Cow<'_, str>> {
    let spelling = node["type"]["desugaredQualType"].as_str()?;
    let desugared = redact_type(spelling);
    (desugared != type_name(node)).then_some(desugared)
}

fn children(node: &Value) -> impl Iterator<Item = &Value> {
    node["inner"].as_array().into_iter().flatten()
}

fn constant_u64(node: &Value) -> Option<u64> {
    children(node)
        .find(|child| child["kind"] == "ConstantExpr")?
        .get("value")?
        .as_str()?
        .parse()
        .ok()
}

fn record_layout_attributes(node: &Value, item: &mut Value) {
    let mut alignments = Vec::new();
    for attribute in children(node) {
        match attribute["kind"].as_str() {
            Some("PackedAttr") => item["packed"] = json!(true),
            Some("AlignedAttr") => alignments.push(constant_u64(attribute)),
            // Clang's JSON exposes the attribute but not the packing value.
            Some("MaxFieldAlignmentAttr") => item["has_max_field_alignment"] = json!(true),
            _ => {}
        }
    }
    if !alignments.is_empty() {
        item["alignment"] = json!(alignments);
    }
}

// Clang reports this expression before its implicit conversion to the
// enum's integer type. It need not equal the final enumerator value.
fn cast_enum_initializer(field: &Value) -> Option<&str> {
    let mut expression = children(field).next()?;
    if expression["kind"] != "ImplicitCastExpr" {
        return None;
    }
    while expression["kind"] == "ImplicitCastExpr" {
        let [operand] = expression["inner"].as_array()?.as_slice() else {
            return None;
        };
        expression = operand;
    }
    if expression["kind"] != "ConstantExpr" {
        return None;
    }
    let value = expression["value"].as_str()?;
    let digits = value.strip_prefix('-').unwrap_or(value);
    (!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())).then_some(value)
}

// These are function-table slot ABIs, not byte offsets. Admit only the
// i32 Wasm callback signatures already implemented by TableCallbackType.
// Do not infer a native callable pointer or a data pointer from raw C syntax.
fn callback_ty(c: &str) -> Option<&'static str> {
    let (result, params) = c.trim().split_once("(*)")?;
    let integer = |s: &str| matches!(s.trim(), "int" | "signed int" | "unsigned" | "unsigned int");
    if !integer(result) {
        return None;
    }
    let params = params.trim().strip_prefix('(')?.strip_suffix(')')?.trim();
    if params == "void" {
        Some("GuestFnI32")
    } else if integer(params) {
        Some("GuestFnI32ToI32")
    } else {
        None
    }
}

fn callback_slot(ty: &str) -> bool {
    matches!(ty, "GuestFnI32" | "GuestFnI32ToI32")
}

fn abi_ty(spelling: &str, desugared: Option<&str>) -> Option<&'static str> {
    // Known explicit typedef-to-function-pointer spellings may be used.
    // Keep existing conservative behavior for other aliases.
    ty(spelling).or_else(|| desugared.and_then(callback_ty))
}

// Clang represents a direct function-pointer return as e.g.
// "int (*(void))(int)". The ordinary first-parenthesis split would produce
// the incorrect scalar "int". Parse only this narrow, balanced declarator
// shape; leave other return declarators metadata-only rather than guessing.
fn return_spelling(declaration: &str) -> (Cow<'_, str>, bool) {
    if let Some((prefix, remaining)) = declaration.split_once(" (*(") {
        let mut depth = 1usize;
        for (index, byte) in remaining.bytes().enumerate() {
            match byte {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        let suffix = &remaining[index + 1..];
                        if let Some(params) =
                            suffix.strip_prefix(")(").and_then(|p| p.strip_suffix(')'))
                        {
                            return (Cow::Owned(format!("{prefix} (*)({params})")), true);
                        }
                        break;
                    }
                }
                _ => (),
            }
        }
        return (Cow::Borrowed(declaration), false);
    }
    (
        Cow::Borrowed(
            declaration
                .split_once('(')
                .map(|(x, _)| x.trim())
                .unwrap_or(""),
        ),
        true,
    )
}

fn parameter_abi(item: &Value, i: usize, spelling: &str) -> Option<&'static str> {
    abi_ty(
        spelling,
        item["parameter_desugared_types"]
            .get(i)
            .and_then(Value::as_str),
    )
}

fn return_abi(item: &Value) -> Option<&'static str> {
    abi_ty(
        item["return"].as_str().unwrap_or(""),
        item["return_desugared_type"].as_str(),
    )
}

fn ty(c: &str) -> Option<&'static str> {
    let c = c.trim().trim_start_matches("const ");
    if c.contains("<anonymous") || c.contains("(anonymous namespace)") {
        return None;
    }
    if let Some((_, suffix)) = c.split_once("(*)") {
        // A pointer to an array is still a data pointer, not a callback.
        // Preserve the supported raw guest offset for this prior C ABI.
        let suffix = suffix.trim();
        if suffix.starts_with('[') && suffix.ends_with(']') {
            return Some("GuestPtr");
        }
        return callback_ty(c);
    }
    if c.ends_with('*') {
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

type Aliases<'a> = BTreeMap<String, &'a str>;

fn visit_declarations<'a>(node: &'a Value, scope: &str, visit: &mut impl FnMut(&'a Value, &str)) {
    match node["kind"].as_str() {
        Some("TranslationUnitDecl" | "LinkageSpecDecl") => {
            for child in children(node) {
                visit_declarations(child, scope, visit);
            }
        }
        Some("NamespaceDecl") => {
            if let Some(name) = node["name"].as_str().filter(|name| ident(name)) {
                let inner = format!("{scope}{name}::");
                for child in children(node) {
                    visit_declarations(child, &inner, visit);
                }
            }
        }
        _ => visit(node, scope),
    }
}

fn extract(node: &Value, cfg: &Config, api: &mut BTreeMap<String, Value>) {
    let mut aliases = BTreeMap::new();
    visit_declarations(node, "", &mut |decl, scope| {
        if matches!(decl["kind"].as_str(), Some("TypedefDecl" | "TypeAliasDecl"))
            && let Some(name) = decl["name"].as_str().filter(|name| ident(name))
        {
            let ty = &decl["type"];
            if let Some(spelling) = ty["desugaredQualType"]
                .as_str()
                .or_else(|| ty["qualType"].as_str())
            {
                aliases.insert(format!("{scope}{name}"), spelling);
            }
        }
        extract_declaration(decl, cfg, api, scope, &aliases);
    });
}

fn extract_declaration(
    node: &Value,
    cfg: &Config,
    api: &mut BTreeMap<String, Value>,
    scope: &str,
    aliases: &Aliases<'_>,
) {
    let kind = node["kind"].as_str().unwrap_or("");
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
    let declaration = type_name(node);
    let mut item = json!({"kind": kind, "type": declaration});
    match kind {
        "FunctionDecl" => {
            let parameters: Vec<_> = children(node)
                .filter(|x| x["kind"] == "ParmVarDecl")
                .collect();
            let params: Vec<_> = parameters.iter().map(|param| type_name(param)).collect();
            let desugared: Vec<_> = parameters
                .iter()
                .map(|param| desugared_type(param))
                .collect();
            if desugared.iter().any(Option::is_some) {
                item["parameter_desugared_types"] = json!(desugared);
            }
            let (ret_spelling, return_resolved) = return_spelling(&declaration);
            let ret = ret_spelling.as_ref();
            item["parameters"] = json!(params);
            item["symbol"] = json!(name);
            item["variadic"] = json!(node["variadic"] == true);
            item["return"] = json!(ret);
            // FunctionDecl has no separate return type node. Only resolve
            // complete alias names from the declaration's own scope or
            // explicitly global names, without interpreting declarators.
            let alias = if let Some(absolute) = ret.strip_prefix("::") {
                Cow::Borrowed(absolute)
            } else if scope.is_empty() {
                Cow::Borrowed(ret)
            } else {
                Cow::Owned(format!("{scope}{ret}"))
            };
            if let Some(desugared) = aliases
                .get(alias.as_ref())
                .map(|spelling| redact_type(spelling))
                .filter(|spelling| spelling != ret)
            {
                item["return_desugared_type"] = json!(desugared);
            }
            let return_type = return_resolved.then(|| return_abi(&item)).flatten();
            let parameter_types: Vec<_> = params
                .iter()
                .enumerate()
                .map(|(i, p)| parameter_abi(&item, i, p))
                .collect();
            // Mark the migration in API snapshots, without changing the
            // metadata or Rust source for existing non-callback bindings.
            if parameter_types.iter().flatten().any(|t| callback_slot(t)) {
                item["parameter_binding_types"] = json!(parameter_types);
            }
            if return_type.is_some_and(callback_slot) {
                item["return_binding_type"] = json!(return_type);
            }
            item["callable"] = json!(
                node["variadic"] != true
                    && !declaration.contains("<anonymous")
                    && node["mangledName"]
                        .as_str()
                        .map_or(scope.is_empty(), |n| n == name)
                    && return_type.is_some()
                    && parameter_types.iter().all(|p| p.is_some_and(|t| t != "()"))
            );
        }
        "EnumDecl" | "RecordDecl" | "CXXRecordDecl" => {
            if kind == "EnumDecl" {
                let underlying = &node["fixedUnderlyingType"];
                if let Some(ty) = underlying["desugaredQualType"]
                    .as_str()
                    .or_else(|| underlying["qualType"].as_str())
                {
                    item["underlying_type"] = json!(redact_type(ty));
                }
                if node["scopedEnumTag"].is_string() {
                    item["scoped"] = json!(true);
                }
            }
            if matches!(kind, "RecordDecl" | "CXXRecordDecl")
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
            if kind != "EnumDecl" {
                record_layout_attributes(node, &mut item);
            }
            for field in children(node) {
                if field["kind"] == "AccessSpecDecl" {
                    access = field["access"].as_str().unwrap_or("private");
                    continue;
                }
                let bit_field = field["kind"] == "FieldDecl" && field["isBitfield"] == true;
                if field["isImplicit"] == true || (!bit_field && !field["name"].is_string()) {
                    continue;
                }
                let mut member = json!({"kind":field["kind"], "name":field["name"], "type":type_name(field), "access":access});
                if field["kind"] == "FieldDecl" {
                    if let Some(desugared) = desugared_type(field) {
                        member["desugared_type"] = json!(desugared);
                    }
                    if bit_field {
                        member["bit_width"] = json!(constant_u64(field));
                    }
                    record_layout_attributes(field, &mut member);
                }
                if field["kind"] == "EnumConstantDecl" {
                    member["value"] = children(field)
                        .find_map(|x| x.get("value"))
                        .cloned()
                        .unwrap_or(Value::Null);
                    if let Some(initializer) = cast_enum_initializer(field) {
                        member["initializer_value"] = json!(initializer);
                    }
                }
                fields.push(member);
            }
            // Clang does not report completeDefinition for an enum.
            // A forward declaration has no enumerators to replace.
            if kind == "EnumDecl"
                && fields.is_empty()
                && api
                    .get(&format!("{kind}:{qualified}"))
                    .and_then(|previous| previous["members"].as_array())
                    .is_some_and(|members| !members.is_empty())
            {
                return;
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
        format!("{kind}:{qualified}:{declaration}")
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
    // A non-callback recipe retains byte-identical ordinary bindings.
    let mut emitted_slots = std::collections::BTreeSet::new();
    for item in api.values().filter(|item| item["callable"] == true) {
        if let Some(ty) = return_abi(item).filter(|t| callback_slot(t)) {
            emitted_slots.insert(ty);
        }
        for (i, p) in item["parameters"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            if let Some(ty) =
                parameter_abi(item, i, p.as_str().unwrap_or("")).filter(|t| callback_slot(t))
            {
                emitted_slots.insert(ty);
            }
        }
    }
    for ty in emitted_slots {
        out.push_str(&format!(
            r#"
/// A guest function-table slot of the declared Wasm ABI, never a memory offset.
/// Construction identifies a slot; the guest runtime still checks the actual
/// table entry and signature at invocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct {ty}(u32);
impl {ty} {{
    pub fn from_slot(slot: u32) -> Self {{ Self(slot) }}
    pub fn slot(self) -> u32 {{ self.0 }}
}}
"#
        ));
    }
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
            let t = parameter_abi(item, idx, c.as_str().unwrap_or("")).ok_or("unsupported type")?;
            params.push(t);
            args.push(match t {
                "f32" | "f64" => format!("p{idx}.to_bits() as u64"),
                "GuestPtr" | "GuestFnI32" | "GuestFnI32ToI32" => format!("p{idx}.0 as u64"),
                _ => format!("p{idx} as u64"),
            });
        }
        let ret = return_abi(item).ok_or("unsupported return type")?;
        let (result, expr) = if cfg.errors.iter().any(|n| n == name) {
            if ret != "i32" {
                return Err(format!("{name} must return a signed status"));
            }
            (
                "()",
                "if v as i32 != 0 { return Err(Error::Status(v as i32)); }".to_string(),
            )
        } else if cfg.nullable.iter().any(|n| n == name) {
            let nullable = match ret {
                "GuestPtr" => "Option<GuestPtr>",
                "GuestFnI32" => "Option<GuestFnI32>",
                "GuestFnI32ToI32" => "Option<GuestFnI32ToI32>",
                _ => return Err(format!("{name} must return a supported pointer")),
            };
            (
                nullable,
                format!("(v as u32 != 0).then_some({ret}(v as u32))"),
            )
        } else {
            (
                ret,
                match ret {
                    "f32" => "f32::from_bits(v as u32)".into(),
                    "f64" => "f64::from_bits(v)".into(),
                    "GuestPtr" | "GuestFnI32" | "GuestFnI32ToI32" => format!("{ret}(v as u32)"),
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
    fn preserves_anonymous_type_shape_and_rejects_wrappers() {
        let cfg = Config {
            include: vec!["api_*".into()],
            ..Default::default()
        };
        let ast = json!({"kind":"TranslationUnitDecl","inner":[
            {"kind":"RecordDecl","name":"api_container","tagUsed":"struct","inner":[
                {"kind":"FieldDecl","name":"field","type":{"qualType":"union (unnamed at /fake/include/types.h:3:2)"}},
                {"kind":"FieldDecl","name":"pointer","type":{"qualType":"struct (unnamed at C:\\fake\\types.h:4:2) *"}}
            ]},
            {"kind":"FunctionDecl","name":"api_read","mangledName":"api_read",
                "type":{"qualType":"int (struct (unnamed at /fake/include/types.h:7:4) *)"},"inner":[
                {"kind":"ParmVarDecl","type":{"qualType":"struct (unnamed at /fake/include/types.h:7:4) *"}}
            ]},
            {"kind":"FunctionDecl","name":"api_pointer","mangledName":"api_pointer",
                "type":{"qualType":"struct sample::(anonymous at fake.hh:12:1) *(void)"}}
        ]});
        let mut api = BTreeMap::new();
        extract(&ast, &cfg, &mut api);
        let fields = &api["RecordDecl:api_container"]["members"];
        assert_eq!(fields[0]["type"], "union <anonymous>");
        assert_eq!(fields[1]["type"], "struct <anonymous> *");
        let read = &api["FunctionDecl:api_read"];
        assert_eq!(read["type"], "int (struct <anonymous> *)");
        assert_eq!(read["return"], "int");
        assert_eq!(read["parameters"], json!(["struct <anonymous> *"]));
        assert_eq!(read["callable"], false);
        let pointer = &api["FunctionDecl:api_pointer"];
        assert_eq!(pointer["return"], "struct sample::<anonymous> *");
        assert_eq!(pointer["callable"], false);
        assert!(!json!(api).to_string().contains("fake"));
        assert!(!rust(&api, &cfg).unwrap().contains("pub fn call_api_"));
    }

    #[test]
    fn ambiguous_location_spellings_stay_opaque() {
        for ty in [
            "int (Type at /fake/include/types.h:1:2)",
            "struct (unnamed at /fake/(generated)/types.h:1:2) *",
            "struct (unnamed at /fake/types.h) *",
            "int (struct (unnamed at /fake/types.h:1:2) *, /fake/other.h)",
            "int (struct (unnamed at /fake/types.h:1:2) *, other.h:2:3)",
        ] {
            assert_eq!(type_name(&json!({"type":{"qualType":ty}})), "<anonymous>");
        }
        assert_eq!(ty("struct <anonymous> *"), None);
        assert_eq!(ty("struct (anonymous namespace)::Foo *"), None);
    }

    #[test]
    fn records_fixed_enum_width_and_scoping() {
        let cfg = Config {
            include: vec!["api_state".into()],
            ..Default::default()
        };
        let mut node = json!({
            "kind":"EnumDecl","name":"api_state",
            "fixedUnderlyingType":{"qualType":"Word","desugaredQualType":"unsigned short"},
            "inner":[{"kind":"EnumConstantDecl","name":"ready","type":{"qualType":"api_state"}}]
        });
        let snapshot = |node: &Value| {
            let mut api = BTreeMap::new();
            extract(node, &cfg, &mut api);
            api.remove("EnumDecl:api_state").unwrap()
        };
        let unscoped = snapshot(&node);
        assert_eq!(unscoped["underlying_type"], "unsigned short");
        assert!(unscoped.get("scoped").is_none());

        node["fixedUnderlyingType"]["desugaredQualType"] = json!("unsigned long long");
        let widened = snapshot(&node);
        assert_eq!(widened["underlying_type"], "unsigned long long");
        assert_eq!(widened["members"], unscoped["members"]);

        node["scopedEnumTag"] = json!("class");
        let scoped = snapshot(&node);
        assert_eq!(scoped["scoped"], true);
        assert_eq!(scoped["members"], widened["members"]);

        node["scopedEnumTag"] = json!("struct");
        assert_eq!(snapshot(&node), scoped);

        node.as_object_mut().unwrap().remove("fixedUnderlyingType");
        node.as_object_mut().unwrap().remove("scopedEnumTag");
        let ordinary = snapshot(&node);
        assert!(ordinary.get("underlying_type").is_none());
        assert!(ordinary.get("scoped").is_none());
    }

    #[test]
    fn forward_redeclarations_keep_record_fields_and_enumerators() {
        let cfg = Config {
            include: vec!["api_*".into()],
            ..Default::default()
        };
        let declarations = [
            json!({"kind":"RecordDecl","name":"api_record","tagUsed":"struct"}),
            json!({"kind":"EnumDecl","name":"api_state",
                "fixedUnderlyingType":{"qualType":"unsigned int"},"scopedEnumTag":"class"}),
        ];
        let mut definitions = declarations.clone();
        definitions[0]["completeDefinition"] = json!(true);
        definitions[0]["inner"] = json!([
            {"kind":"FieldDecl","name":"value","type":{"qualType":"unsigned int"}}
        ]);
        definitions[1]["inner"] = json!([
            {"kind":"EnumConstantDecl","name":"ready","type":{"qualType":"api_state"}}
        ]);
        let snapshot = |nodes: &[Value]| {
            let mut api = BTreeMap::new();
            extract(
                &json!({"kind":"TranslationUnitDecl","inner":nodes}),
                &cfg,
                &mut api,
            );
            api
        };
        let expected = snapshot(&definitions);
        let incomplete = snapshot(&declarations);
        assert_ne!(incomplete, expected);
        assert_eq!(
            snapshot(&[declarations.clone(), definitions.clone()].concat()),
            expected
        );
        assert_eq!(snapshot(&[definitions, declarations].concat()), expected);
    }

    #[test]
    fn records_clang_bit_widths_and_explicit_layout_attributes() {
        let cfg = Config {
            include: vec!["api_record".into()],
            ..Default::default()
        };
        let mut ast = json!({"kind":"RecordDecl","name":"api_record","tagUsed":"struct",
            "completeDefinition":true,"inner":[
                {"kind":"PackedAttr","range":{"begin":{"file":"/fake/include/layout.h"}}},
                {"kind":"AlignedAttr","inner":[{"kind":"ConstantExpr","value":"16"}]},
                {"kind":"MaxFieldAlignmentAttr"},
                {"kind":"FieldDecl","name":"state","isBitfield":true,"type":{"qualType":"unsigned int"},"inner":[
                    {"kind":"ConstantExpr","value":"3"}
                ]},
                {"kind":"FieldDecl","isBitfield":true,"type":{"qualType":"unsigned int"},"inner":[
                    {"kind":"ConstantExpr","value":"0"}
                ]},
                {"kind":"FieldDecl","name":"other","type":{"qualType":"int"},"inner":[
                    {"kind":"AlignedAttr","inner":[{"kind":"ConstantExpr","value":"8"}]},
                    {"kind":"AlignedAttr"}
                ]}
            ]
        });
        let snapshot = |node: &Value| {
            let mut api = BTreeMap::new();
            extract(node, &cfg, &mut api);
            api.remove("RecordDecl:api_record").unwrap()
        };
        let original = snapshot(&ast);
        assert_eq!(original["packed"], true);
        assert_eq!(original["alignment"], json!([16]));
        assert_eq!(original["has_max_field_alignment"], true);
        assert_eq!(original["members"][0]["bit_width"], 3);
        assert_eq!(original["members"][1]["name"], Value::Null);
        assert_eq!(original["members"][1]["bit_width"], 0);
        assert_eq!(original["members"][2]["alignment"], json!([8, null]));
        assert!(!original.to_string().contains("/fake/include"));

        ast["inner"][3]["inner"][0]["value"] = json!("4");
        assert_ne!(snapshot(&ast), original);
    }

    #[test]
    fn keeps_cast_enum_initializers_distinct_from_final_values() {
        let cfg = Config {
            include: vec!["api_state".into()],
            ..Default::default()
        };
        let ast = json!({"kind":"EnumDecl","name":"api_state",
            "fixedUnderlyingType":{"qualType":"unsigned int"},"inner":[
                {"kind":"EnumConstantDecl","name":"converted","inner":[
                    {"kind":"ImplicitCastExpr","inner":[{"kind":"ConstantExpr","value":"-1"}]}
                ]},
                {"kind":"EnumConstantDecl","name":"direct","inner":[
                    {"kind":"ConstantExpr","value":"7"}
                ]},
                {"kind":"EnumConstantDecl","name":"implicit"},
                {"kind":"EnumConstantDecl","name":"unchecked","inner":[
                    {"kind":"ImplicitCastExpr","inner":[{"kind":"IntegerLiteral","value":"5"}]}
                ]}
            ]
        });
        let mut api = BTreeMap::new();
        extract(&ast, &cfg, &mut api);
        let members = api["EnumDecl:api_state"]["members"].as_array().unwrap();
        assert_eq!(members[0]["initializer_value"], "-1");
        assert_eq!(members[0]["value"], Value::Null);
        assert_eq!(members[1]["value"], "7");
        for member in &members[1..] {
            assert!(member.get("initializer_value").is_none());
        }
        assert_eq!(members[2]["value"], Value::Null);
    }

    #[test]
    fn retains_spelled_and_desugared_alias_types() {
        let cfg = Config {
            include: vec!["api_*".into(), "sample::api_*".into()],
            ..Default::default()
        };
        let ast = json!({"kind":"TranslationUnitDecl","inner":[
            {"kind":"TypedefDecl","name":"Word","type":{"qualType":"unsigned short"}},
            {"kind":"RecordDecl","name":"api_record","completeDefinition":true,"inner":[
                {"kind":"FieldDecl","name":"value","type":{"qualType":"Word","desugaredQualType":"unsigned short"}},
                {"kind":"FieldDecl","name":"opaque","type":{"qualType":"Shape",
                    "desugaredQualType":"struct (unnamed at /fake/include/record.h:7:3)"}}
            ]},
            {"kind":"FunctionDecl","name":"api_read","type":{"qualType":"Word (Word, int)"},"inner":[
                {"kind":"ParmVarDecl","type":{"qualType":"Word","desugaredQualType":"unsigned short"}},
                {"kind":"ParmVarDecl","type":{"qualType":"int"}}
            ]},
            {"kind":"NamespaceDecl","name":"sample","inner":[
                {"kind":"TypeAliasDecl","name":"Word","type":{"qualType":"unsigned long long"}},
                {"kind":"FunctionDecl","name":"api_read","mangledName":"_ZN6sample8api_readEv",
                    "type":{"qualType":"Word ()"}}
            ]}
        ]});
        let mut api = BTreeMap::new();
        extract(&ast, &cfg, &mut api);
        assert_eq!(api.len(), 3);
        let fields = &api["RecordDecl:api_record"]["members"];
        assert_eq!(fields[0]["type"], "Word");
        assert_eq!(fields[0]["desugared_type"], "unsigned short");
        assert_eq!(fields[1]["desugared_type"], "struct <anonymous>");
        let c = &api["FunctionDecl:api_read"];
        assert_eq!(c["return"], "Word");
        assert_eq!(c["return_desugared_type"], "unsigned short");
        assert_eq!(c["parameters"], json!(["Word", "int"]));
        assert_eq!(
            c["parameter_desugared_types"],
            json!(["unsigned short", null])
        );
        assert_eq!(c["callable"], false);
        let cpp = &api["FunctionDecl:sample::api_read:Word ()"];
        assert_eq!(cpp["return_desugared_type"], "unsigned long long");
        assert!(!json!(api).to_string().contains("/fake/"));
    }

    #[test]
    fn return_metadata_does_not_use_later_alias_declarations() {
        let cfg = Config {
            include: vec!["sample::api_*".into()],
            ..Default::default()
        };
        let ast = json!({"kind":"TranslationUnitDecl","inner":[
            {"kind":"TypeAliasDecl","name":"Word","type":{"qualType":"unsigned int"}},
            {"kind":"NamespaceDecl","name":"sample","inner":[
                {"kind":"FunctionDecl","name":"api_early","mangledName":"_ZN6sample9api_earlyEv",
                    "type":{"qualType":"Word ()"}},
                {"kind":"TypeAliasDecl","name":"Word","type":{"qualType":"double"}},
                {"kind":"FunctionDecl","name":"api_late","mangledName":"_ZN6sample8api_lateEv",
                    "type":{"qualType":"Word ()"}}
            ]}
        ]});
        let mut api = BTreeMap::new();
        extract(&ast, &cfg, &mut api);
        assert!(
            api["FunctionDecl:sample::api_early:Word ()"]
                .get("return_desugared_type")
                .is_none()
        );
        assert_eq!(
            api["FunctionDecl:sample::api_late:Word ()"]["return_desugared_type"],
            "double"
        );
    }

    #[test]
    fn callback_slots_are_typed_from_direct_and_desugared_clang_abi() {
        assert_eq!(ty("int (*)(int)"), Some("GuestFnI32ToI32"));
        assert_eq!(ty("unsigned int (*)(void)"), Some("GuestFnI32"));
        for unsupported in [
            "float (*)(int)",
            "int (*)(float)",
            "int (*)(int, int)",
            "int (*)()",
            "int (*const)(int)",
            "void (*)(void)",
        ] {
            assert_eq!(ty(unsupported), None, "{unsupported}");
        }
        assert_eq!(ty("int *"), Some("GuestPtr"));
        assert_eq!(ty("int (*)[4]"), Some("GuestPtr"));
        assert_eq!(ty("const unsigned char (*)[8]"), Some("GuestPtr"));
        assert_eq!(ty("int (*)(int (*)(int))"), None);
        assert_eq!(
            return_spelling("int (*(void))(int)"),
            ("int (*)(int)".into(), true)
        );
        assert_eq!(return_spelling("int (*(int))[4]").1, false);
        assert_eq!(
            return_spelling("int (int (*)(int), int)"),
            ("int".into(), true)
        );
        let cfg = Config {
            include: vec!["*".into()],
            nullable: vec!["direct_return".into(), "alias_return".into()],
            ..Default::default()
        };
        let ast = json!({"kind":"TranslationUnitDecl","inner":[
            {"kind":"TypedefDecl","name":"Callback","type":{"qualType":"int (*)(int)"}},
            {"kind":"FunctionDecl","name":"direct","type":{"qualType":"int (int (*)(int), int)"},"inner":[
                {"kind":"ParmVarDecl","type":{"qualType":"int (*)(int)"}},
                {"kind":"ParmVarDecl","type":{"qualType":"int"}}
            ]},
            {"kind":"FunctionDecl","name":"alias","type":{"qualType":"int (Callback, int)"},"inner":[
                {"kind":"ParmVarDecl","type":{"qualType":"Callback","desugaredQualType":"int (*)(int)"}},
                {"kind":"ParmVarDecl","type":{"qualType":"int"}}
            ]},
            {"kind":"FunctionDecl","name":"direct_return","type":{"qualType":"int (*(void))(int)"}},
            {"kind":"FunctionDecl","name":"alias_return","type":{"qualType":"Callback (void)"}},
            {"kind":"FunctionDecl","name":"zero","type":{"qualType":"int (int (*)(void))"},"inner":[
                {"kind":"ParmVarDecl","type":{"qualType":"int (*)(void)"}}
            ]},
            {"kind":"FunctionDecl","name":"invalid","type":{"qualType":"int (int (*)(float))"},"inner":[
                {"kind":"ParmVarDecl","type":{"qualType":"int (*)(float)"}}
            ]},
            {"kind":"FunctionDecl","name":"bad_return","type":{"qualType":"int (*(void))[4]"}},
            {"kind":"FunctionDecl","name":"data_pointer","type":{"qualType":"int (int *)"},"inner":[
                {"kind":"ParmVarDecl","type":{"qualType":"int *"}}
            ]}
        ]});
        let mut api = BTreeMap::new();
        extract(&ast, &cfg, &mut api);
        let direct = &api["FunctionDecl:direct"];
        let alias = &api["FunctionDecl:alias"];
        assert_eq!(
            direct["parameter_binding_types"],
            json!(["GuestFnI32ToI32", "i32"])
        );
        assert_eq!(
            alias["parameter_binding_types"],
            direct["parameter_binding_types"]
        );
        assert_eq!(api["FunctionDecl:direct_return"]["return"], "int (*)(int)");
        assert_eq!(
            api["FunctionDecl:alias_return"]["return_binding_type"],
            "GuestFnI32ToI32"
        );
        assert_eq!(api["FunctionDecl:bad_return"]["callable"], false);
        assert_eq!(api["FunctionDecl:invalid"]["callable"], false);
        let output = rust(&api, &cfg).unwrap();
        assert!(output.contains("pub struct GuestFnI32(u32);"));
        assert!(output.contains("pub struct GuestFnI32ToI32(u32);"));
        assert!(output.contains("p0: GuestFnI32ToI32"));
        assert!(output.contains("p0: GuestPtr"));
        assert!(output.contains("Result<Option<GuestFnI32ToI32>, Error>"));
        assert!(!output.contains("pub fn call_invalid"));
        assert!(!output.contains("pub fn call_bad_return"));
        // A table slot is not a nullable data pointer suitable for RAII.
        let wrong_resource = Config {
            resources: BTreeMap::from([("direct_return".into(), "data_pointer".into())]),
            ..cfg
        };
        assert!(rust(&api, &wrong_resource).is_err());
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
