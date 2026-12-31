#!/usr/bin/env python3
"""Exact test-only source localization. No guest memory/reference/host payload output."""
import hashlib,re,json
ORIGINAL='202ed7ac0f6157853a7ea29db1c4c56274ca4755da460bf6e0cfdc304c8bd073'
def sha(b):return hashlib.sha256(b).hexdigest()
def require(x,why):
    if not x:raise ValueError(why)
HELPER=r'''
// IGATA_DIAGNOSTIC_TEST_ONLY
mod igata_diagnostic {
    use std::cell::Cell;
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::Relaxed};
    static PHASE: AtomicU8 = AtomicU8::new(0);
    static FIRST: AtomicBool = AtomicBool::new(false);
    static OCCURRENCES: [AtomicU64;34] = [const { AtomicU64::new(0) };34];
    fn number(x: Option<u64>) -> String {x.map(|n| n.to_string()).unwrap_or_else(|| "null".into())}
    fn emit(event: &str, site: u8, occurrence: u64, a: Option<u64>, b: Option<u64>, sa: Option<u64>, sb: Option<u64>) {
        // No diagnostic bytes on libtest output, no payload, no path in record.
        // A missing or failed write means the observer cannot classify the first fault.
        let Some(path)=std::env::var_os("IGATA_DUCKDB_STAGE_FILE") else {return;};
        if let Ok(mut f)=std::fs::OpenOptions::new().append(true).open(path) {
            let counts: [u64;33] = std::array::from_fn(|i| OCCURRENCES[i+1].load(Relaxed));
            let _ = writeln!(f,"{{\"event\":\"{}\",\"phase\":{},\"site\":{},\"occurrence\":{},\"count_actual\":{},\"count_expected\":{},\"sum_actual\":{},\"sum_expected\":{},\"site_counts\":{:?}}}",
                event,PHASE.load(Relaxed),site,occurrence,number(a),number(b),number(sa),number(sb),counts);
        }
    }
    pub fn phase(n:u8) {PHASE.store(n,Relaxed);emit("phase",0,0,None,None,None,None);}
    pub fn complete() {emit("complete",0,0,None,None,None,None);}
    fn bounded<T:Copy+TryInto<u64>>(n:T)->Option<u64>{n.try_into().ok().filter(|n|*n<=4294967296)}
    pub struct Attempt {site:u8, occurrence:u64, done:bool, actual:Cell<Option<u64>>, expected:Cell<Option<u64>>, sum_actual:Cell<Option<u64>>, sum_expected:Cell<Option<u64>>}
    impl Attempt {
        pub fn new(site:u8)->Self {
            let occurrence=OCCURRENCES[site as usize].fetch_add(1,Relaxed).saturating_add(1);
            Self{site,occurrence,done:false,actual:Cell::new(None),expected:Cell::new(None),sum_actual:Cell::new(None),sum_expected:Cell::new(None)}
        }
        pub fn actual<T:Copy+TryInto<u64>>(&self,n:T)->T {self.actual.set(bounded(n));n}
        pub fn expected<T:Copy+TryInto<u64>>(&self,n:T)->T {self.expected.set(bounded(n));n}
        pub fn sums(&self,a:Option<usize>,b:Option<usize>) {self.sum_actual.set(a.and_then(bounded));self.sum_expected.set(b.and_then(bounded));}
        pub fn ok(&mut self) {self.done=true;}
        fn report(&self) {
            if !FIRST.swap(true,Relaxed) {
                emit("first_failure",self.site,self.occurrence,self.actual.get(),self.expected.get(),self.sum_actual.get(),self.sum_expected.get());
            }
        }
        pub fn explicit_failure(&mut self) {self.report();self.done=true;}
    }
    impl Drop for Attempt {
        fn drop(&mut self) {if !self.done && std::thread::panicking(){self.report();}}
    }
}
macro_rules! igata_diagnostic_attempt {
    ($site:expr, $guard:ident, $value:expr) => {{
        let mut $guard = igata_diagnostic::Attempt::new($site);
        let igata_diagnostic_value = $value;
        $guard.ok();
        igata_diagnostic_value
    }};
}
'''
# Each replacement is tied to original exact one-based complete line span.
# The original operation remains inside a single-evaluation wrapper. Count
# instrumentation consumes and returns only already-evaluated bounded scalars.
def wrap(site,expr):return f'igata_diagnostic_attempt!({site}, igd, {expr})'
def counted(site,left,right):return wrap(site,f'assert_eq!(igd.actual({left}), igd.expected({right}))')
def operation_sites(original):
    lines=original.splitlines(keepends=True);edits=[]
    def edit(first,last,old,new,site_ids):
        full=''.join(lines[first-1:last]);require(full.count(old)==1,'assertion source span mismatch')
        edits.append((first,last,full,full.replace(old,new,1),site_ids))
    edit(18,18,'assert_eq!(memory.len(), expected.len())',counted(1,'memory.len()','expected.len()'),[1])
    edit(20,23,'panic!(', 'igata_diagnostic::Attempt::new(2).explicit_failure();\n        panic!(',[2])
    edit(32,36,'assert_eq!(\n                    vm.rt.globals[globals], b.value,\n                    "imported global {}",\n                    b.name\n                )',wrap(3,'assert_eq!(\n                    vm.rt.globals[globals], b.value,\n                    "imported global {}",\n                    b.name\n                )'),[3])
    edit(40,40,'assert_eq!(vm.rt.table_size_at(0), b.value)',counted(4,'vm.rt.table_size_at(0)','b.value'),[4])
    edit(42,42,'assert_eq!(vm.rt.size(), b.value)',counted(5,'vm.rt.size()','b.value'),[5])
    edit(45,45,'assert_eq!(globals, 285)',counted(6,'globals','285'),[6])
    for site,line,expr in [
        (7,50,'parse_bindings(include_str!("loader.tsv")).unwrap()'),
        (8,51,'parse_bindings(include_str!("linked.tsv")).unwrap()'),
        (9,52,'parse_bindings(include_str!("before-ctors-bindings.tsv")).unwrap()'),
        (10,53,'parse_bindings(include_str!("after-ctors-bindings.tsv")).unwrap()'),
        (11,55,'check_linked_order(&initial, b).unwrap()'),
        (13,66,'parse_host_counts(include_str!("ctor-host-calls.tsv")).unwrap()'),
        (16,69,'Instance::new(ConstructorHost::new(initial.clone()), Limits::default()).unwrap()'),
        (18,85,'b.value.checked_sub(a.value).unwrap()'),
        (27,109,'std::fs::read("tests/before-ctors.bin").unwrap()'),
        (28,110,'std::fs::read("tests/after-ctors.bin").unwrap()'),
    ]:edit(line,line,expr,wrap(site,expr),[site])
    expr='parse_guest_slots(\n        include_str!("guest-slots.tsv"),\n        42171,\n        69632,\n        SIGNATURES.len(),\n        27184,\n    )\n    .unwrap()'
    edit(58,65,expr,wrap(12,expr),[12])
    edit(67,67,'assert_eq!(expected_host.len(), 12)',counted(14,'expected_host.len()','12'),[14])
    edit(68,68,'assert_eq!(expected_host.values().sum::<usize>(), 43)',counted(15,'expected_host.values().sum::<usize>()','43'),[15])
    edit(70,70,'assert!(vm.host.calls.is_empty())',wrap(17,'{ igd.actual(vm.host.calls.len()); igd.expected(0usize); assert!(vm.host.calls.is_empty()) }'),[17])
    edit(86,86,'assert_eq!(vm.rt.table_grow(u64::MAX, delta), a.value)',counted(19,'vm.rt.table_grow(u64::MAX, delta)','a.value'),[19])
    edit(88,88,'assert_eq!(b.value, a.value)',counted(20,'b.value','a.value'),[20])
    edit(91,91,'assert_eq!(globals, 285)',counted(21,'globals','285'),[21])
    edit(93,93,'assert_eq!(vm.rt.table_get(u64::from(slot.slot)).unwrap(), u64::MAX)',wrap(23,f'assert_eq!({wrap(22,"vm.rt.table_get(u64::from(slot.slot)).unwrap()")}, u64::MAX)'),[22,23])
    expr='vm.rt\n            .table_set(u64::from(slot.slot), u64::from(slot.function))\n            .unwrap()'
    edit(96,98,expr,wrap(24,expr),[24])
    edit(106,106,'assert_eq!(vm.invoke("__wasm_apply_data_relocs", &[]), Ok(vec![]))',wrap(25,'assert_eq!(vm.invoke("__wasm_apply_data_relocs", &[]), Ok(vec![]))'),[25])
    edit(107,107,'assert!(vm.host.calls.is_empty())',wrap(26,'{ igd.actual(vm.host.calls.len()); igd.expected(0usize); assert!(vm.host.calls.is_empty()) }'),[26])
    edit(111,111,'assert_eq!(before_memory.len(), 256 * 65536)',counted(29,'before_memory.len()','256 * 65536'),[29])
    edit(112,112,'assert_eq!(after_memory.len(), before_memory.len())',counted(30,'after_memory.len()','before_memory.len()'),[30])
    edit(115,115,'assert_eq!(vm.invoke("__wasm_call_ctors", &[]), Ok(vec![]))',wrap(31,'assert_eq!(vm.invoke("__wasm_call_ctors", &[]), Ok(vec![]))'),[31])
    edit(118,118,'assert_eq!(vm.host.calls, expected_host)',wrap(32,'{ igd.actual(vm.host.calls.len()); igd.expected(expected_host.len()); igd.sums(vm.host.calls.values().try_fold(0usize,|a,b|a.checked_add(*b)), expected_host.values().try_fold(0usize,|a,b|a.checked_add(*b))); assert_eq!(vm.host.calls, expected_host) }'),[32])
    edit(119,119,'assert!(vm.host.registered_types() > 0)',wrap(33,'{ igd.expected(1usize); assert!(igd.actual(vm.host.registered_types()) > 0) }'),[33])
    require(sorted(j for e in edits for j in e[4])==list(range(1,34)),'operation inventory')
    return lines,edits
def render(raw):
    require(sha(raw)==ORIGINAL,'original test source pin')
    plain=raw.decode();require(len(re.findall(r'\b(?:assert|assert_eq)!\(',plain))==19 and plain.count('.unwrap()')==13 and len(re.findall(r'\bpanic!\(',plain))==1,'original operation inventory')
    lines,edits=operation_sites(plain)
    # At the Rust lexical level use one macro definition before the original
    # functions; all original source outside exact site wrappers stays byte-identical.
    phases={50:1,69:2,77:3,92:4,106:5,109:6,115:7,116:8}
    by_line={a:(b,old,new,ids) for a,b,old,new,ids in edits}
    require(len(by_line)==len(edits),'duplicate edit start')
    result=[];site_lines={};reverse=[];i=1
    while i<=len(lines):
        if i==17:
            result.append(HELPER+'\n');reverse.append(('delete',len(result)-1,HELPER+'\n'))
        if i in phases:
            marker=f'    igata_diagnostic::phase({phases[i]});\n'
            result.append(marker);reverse.append(('delete',len(result)-1,marker))
        if i==120:
            marker='    igata_diagnostic::complete();\n';result.append(marker);reverse.append(('delete',len(result)-1,marker))
        if i in by_line:
            b,old,new,ids=by_line[i];result.append(new);reverse.append(('restore',len(result)-1,new,old))
            for j in ids:site_lines[str(j)]=i
            i=b+1
        else:result.append(lines[i-1]);i+=1
    check=list(result)
    for op,index,*args in reversed(reverse):
        require(check[index]==args[0],'erasure mismatch')
        if op=='delete':del check[index]
        else:check[index]=args[1]
    require(''.join(check).encode()==raw,'exact erasure failed')
    generated=''.join(result).encode()
    require(len(re.findall(rb'\b(?:assert|assert_eq)!\(',generated))==19 and generated.count(b'.unwrap()')==13 and len(re.findall(rb'\bpanic!\(',generated))==1,'instrumentation altered operation inventory')
    return generated,site_lines

TINY_ORIGINAL='94496f0526441ff7e7fbbeefd4f03072f08bfae14fdb1a1b6862aefd80ba955f'
def render_tiny(raw):
    require(sha(raw)==TINY_ORIGINAL,'exact tiny plain source')
    lines=raw.decode().splitlines(keepends=True);out=[];reverse=[]
    phases={31:1,35:2,40:3,45:4,58:5,60:6,66:7,67:8}
    changes={
        43:('assert_eq!(got_grow, want_grow, "tiny_table_grow")',wrap(19,'assert_eq!(igd.actual(got_grow), igd.expected(want_grow), "tiny_table_grow")')),
        48:('assert_eq!(got_null, want_null, "tiny_slot_null")',wrap(23,'assert_eq!(got_null, want_null, "tiny_slot_null")')),
        63:('assert_eq!(got_word, want_word, "tiny_relocation_word")',wrap(25,'assert_eq!(got_word, want_word, "tiny_relocation_word")')),
        70:('assert_eq!(got_count, want_count, "tiny_host_count")',wrap(32,'assert_eq!(igd.actual(got_count), igd.expected(want_count), "tiny_host_count")'))
    }
    for i,line in enumerate(lines,1):
        if i==30:
            out.append(HELPER+'\n');reverse.append(('delete',len(out)-1,HELPER+'\n'))
        if i in phases:
            m=f'    igata_diagnostic::phase({phases[i]});\n';out.append(m);reverse.append(('delete',len(out)-1,m))
        if i==72:
            m='    igata_diagnostic::complete();\n';out.append(m);reverse.append(('delete',len(out)-1,m))
        if i in changes:
            old,new=changes[i];require(line.count(old)==1,'tiny exact old assertion')
            rendered=line.replace(old,new);out.append(rendered);reverse.append(('restore',len(out)-1,rendered,line))
        else:out.append(line)
    check=list(out)
    for op,index,*args in reversed(reverse):
        require(check[index]==args[0],'tiny erasure failed')
        if op=='delete':del check[index]
        else:check[index]=args[1]
    require(''.join(check).encode()==raw,'tiny oracle erasure')
    return ''.join(out).encode()
