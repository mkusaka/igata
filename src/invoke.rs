//! Explicitly selected scalar Emscripten-style table calls for core guests.
use super::{Module, Res, ValType};
use std::fmt::Write;

fn scalar(ty: ValType) -> Res<char> {
    match ty {
        ValType::I32 => Ok('i'),
        ValType::F32 => Ok('f'),
        ValType::F64 => Ok('d'),
        _ => Err("unsupported invoke wrapper scalar".into()),
    }
}

impl Module {
    pub(super) fn forward_invoke(&mut self, name: &str) -> Res<()> {
        if self.table_refs.first() != Some(&wasmparser::RefType::FUNCREF)
            || self.table64[0]
            || self.shared_tables.contains(&0)
        {
            return Err("invoke forwarding needs a private 32-bit funcref table zero".into());
        }
        let mut found = self
            .imports
            .iter()
            .enumerate()
            .filter(|(_, (module, field))| module == "env" && field == name);
        let Some((id, _)) = found.next() else {
            return Err(format!("missing env.{name} function import").into());
        };
        if found.next().is_some() || self.forwarded.contains_key(&id) {
            return Err(format!("ambiguous or repeated env.{name} import").into());
        }
        let wrapper = self.sig(id as u32);
        let [ValType::I32, params @ ..] = wrapper.params() else {
            return Err("invoke wrapper requires an i32 table index".into());
        };
        let result = match wrapper.results() {
            [] => 'v',
            [ty] => scalar(*ty)?,
            _ => return Err("invoke wrapper requires at most one result".into()),
        };
        let mut expected = format!("invoke_{result}");
        for &param in params {
            expected.push(scalar(param)?);
        }
        if expected != name || self.shared_types[self.funcs[id] as usize] {
            return Err(format!("incompatible invoke wrapper signature for env.{name}").into());
        }
        let mut candidates = self
            .funcs
            .iter()
            .filter(|&&t| {
                let ty = &self.types[t as usize];
                !self.shared_types[t as usize]
                    && ty.params() == params
                    && ty.results() == wrapper.results()
            })
            .map(|&t| self.canonical(t));
        let signature = candidates
            .next()
            .ok_or("no matching invoke target signature")?;
        if candidates.any(|other| other != signature) {
            return Err("ambiguous invoke target signature".into());
        }
        self.forwarded.insert(id, signature);
        Ok(())
    }

    pub(super) fn emit_invoke_wrappers(&self, root: &mut String) -> Res<()> {
        for (id, signature) in &self.forwarded {
            writeln!(root, "fn forward_{id}(rt:&mut Runtime,x:&mut [u64],_:&mut [u64],_:usize,_:usize)->Result<Step,Trap>{{
                rt.tick(1)?;
                let reference=rt.table_get(x[0] as u32 as u64)?;
                let target=indirect_at(reference,{signature},rt)?;
                Ok(Step::Tail(target,1))
            }}")?;
        }
        Ok(())
    }
}
