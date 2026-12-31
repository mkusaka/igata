//! Parse and validate the reference fixture before changing generated state.

use std::collections::{BTreeMap, BTreeSet};

type Check<T> = Result<T, &'static str>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Global,
    Memory,
    Table,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding<'a> {
    pub kind: Kind,
    pub module: &'a str,
    pub name: &'a str,
    pub value: u64,
}

pub fn parse_bindings(source: &str) -> Check<Vec<Binding<'_>>> {
    let mut out = Vec::new();
    let mut keys = BTreeSet::new();
    for line in source.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let [kind, module, name, value] = fields[..] else {
            return Err("invalid binding record");
        };
        let kind = match kind {
            "global" => Kind::Global,
            "memory" => Kind::Memory,
            "table" => Kind::Table,
            _ => return Err("unknown binding kind"),
        };
        if module.is_empty() || name.is_empty() || !keys.insert((fields[0], module, name)) {
            return Err("missing or duplicate binding name");
        }
        let value = value.parse().map_err(|_| "invalid binding value")?;
        out.push(Binding {
            kind,
            module,
            name,
            value,
        });
    }
    Ok(out)
}

pub fn check_linked_order(initial: &[Binding<'_>], linked: &[Binding<'_>]) -> Check<()> {
    if initial.len() != linked.len() {
        return Err("different binding counts");
    }
    for (a, b) in initial.iter().zip(linked) {
        if (a.kind, a.module, a.name) != (b.kind, b.module, b.name) {
            return Err("binding order changed");
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuestSlot {
    pub slot: u32,
    pub function: u32,
}

pub fn parse_guest_slots(
    source: &str,
    initial: u64,
    linked: u64,
    function_count: usize,
    expected: usize,
) -> Check<Vec<GuestSlot>> {
    if initial > linked || linked > u64::from(u32::MAX) {
        return Err("invalid table limits");
    }
    let mut out = Vec::new();
    let mut previous = None;
    for line in source.lines() {
        let (slot, function) = line.split_once('\t').ok_or("invalid guest slot")?;
        let slot = slot.parse::<u32>().map_err(|_| "invalid slot index")?;
        let function = function
            .parse::<u32>()
            .map_err(|_| "invalid function index")?;
        if u64::from(slot) < initial || u64::from(slot) >= linked {
            return Err("guest slot outside appended table");
        }
        if previous.is_some_and(|last| last >= slot) {
            return Err("duplicate or unordered slot");
        }
        if usize::try_from(function).map_err(|_| "function index overflow")? >= function_count {
            return Err("invalid original function index");
        }
        previous = Some(slot);
        out.push(GuestSlot { slot, function });
    }
    if out.len() != expected {
        return Err("guest slot count differs");
    }
    Ok(out)
}

pub fn parse_host_counts(source: &str) -> Check<BTreeMap<String, usize>> {
    let mut counts = BTreeMap::new();
    for line in source.lines() {
        let (name, value) = line.split_once('\t').ok_or("invalid host count")?;
        let (module, function) = name.split_once('.').ok_or("missing host namespace")?;
        if !matches!(module, "env" | "wasi_snapshot_preview1")
            || function.is_empty()
            || !function
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || function.starts_with("invoke_")
        {
            return Err("invalid host callback name");
        }
        let count: usize = value.parse().map_err(|_| "invalid host invocation count")?;
        if count == 0 || counts.insert(name.to_owned(), count).is_some() {
            return Err("missing or duplicate host invocation count");
        }
    }
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_binding_order_before_global_rewrites() {
        let initial = parse_bindings("global\tenv\tg\t0\ntable\tenv\tt\t1\n").unwrap();
        let linked = parse_bindings("global\tenv\tg\t42\ntable\tenv\tt\t3\n").unwrap();
        assert_eq!(check_linked_order(&initial, &linked), Ok(()));
        let reversed = [linked[1], linked[0]];
        assert_eq!(
            check_linked_order(&initial, &reversed),
            Err("binding order changed")
        );
        assert!(parse_bindings("global\tenv\tg\t0\nglobal\tenv\tg\t1\n").is_err());
        assert!(parse_bindings("global\tenv\tg\tNaN\n").is_err());
    }

    #[test]
    fn rejects_slot_mutations_before_installing_any_slots() {
        assert_eq!(
            parse_guest_slots("2\t7\n3\t8\n", 2, 4, 9, 2),
            Ok(vec![
                GuestSlot {
                    slot: 2,
                    function: 7
                },
                GuestSlot {
                    slot: 3,
                    function: 8
                }
            ]),
        );
        for bad in [
            "1\t7\n3\t8",
            "2\t7\n4\t8",
            "2\t7\n2\t8",
            "2\t9\n3\t8",
            "2\t7",
        ] {
            assert!(parse_guest_slots(bad, 2, 4, 9, 2).is_err());
        }
    }

    #[test]
    fn checks_counts_for_direct_host_calls_only() {
        let counts = parse_host_counts(
            "env._embind_register_void\t1\nwasi_snapshot_preview1.environ_get\t1\n",
        )
        .unwrap();
        assert_eq!(counts.len(), 2);
        for bad in [
            "env.invoke_i\t1",
            "bad.callback\t1",
            "env.callback\t0",
            "env.cb\t1\nenv.cb\t2",
        ] {
            assert!(parse_host_counts(bad).is_err());
        }
    }
}
