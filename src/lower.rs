//! Lower validated stack heights to fixed register slots and structured labels
//! to basic blocks. Guest calls trampoline through the explicit frame stack.
use super::*;
use Operator::*;
mod atomic_batch;
mod bulk;
mod entities;
mod expressions;
mod pretest;
mod relocations;
mod spans;

#[derive(Clone, Copy, Default)]
struct Label {
    target: usize,
    otherwise: usize,
    base: usize,
    count: usize,
}
/// Keep control labels only at real branch targets. The smaller position
/// table preserves direct lookups by instruction index.
struct Labels {
    positions: Vec<u32>,
    values: Vec<Label>,
}

impl Labels {
    fn new(root: Label) -> Self {
        Self {
            positions: vec![0],
            values: vec![root],
        }
    }

    fn insert(&mut self, position: usize, label: Label) -> Res<()> {
        debug_assert!(position >= self.positions.len());
        let slot = u32::try_from(self.values.len())?;
        self.positions.resize(position, u32::MAX);
        self.positions.push(slot);
        self.values.push(label);
        Ok(())
    }
}

impl std::ops::Index<usize> for Labels {
    type Output = Label;

    fn index(&self, position: usize) -> &Label {
        &self.values[self.positions[position] as usize]
    }
}

impl std::ops::IndexMut<usize> for Labels {
    fn index_mut(&mut self, position: usize) -> &mut Label {
        &mut self.values[self.positions[position] as usize]
    }
}

#[test]
fn control_labels_keep_instruction_indices_without_padding_label_values() {
    let mut labels = Labels::new(Label::default());
    labels
        .insert(
            129,
            Label {
                base: 3,
                ..Label::default()
            },
        )
        .unwrap();
    labels
        .insert(
            513,
            Label {
                target: 513,
                ..Label::default()
            },
        )
        .unwrap();
    labels[129].target = 514;
    assert_eq!(labels.values.len(), 3);
    assert_eq!(labels[0].base, 0);
    assert_eq!((labels[129].base, labels[129].target), (3, 514));
    assert_eq!(labels[513].target, 513);
}

fn memory(i: u32) -> String {
    if i == 0 {
        "rt".into()
    } else {
        format!("rt.extra[{}]", i - 1)
    }
}
fn jump(l: Label, top: usize) -> String {
    let from = top - l.count;
    let copy = if l.count > 0 && from != l.base {
        format!(
            "x.copy_within({from}..{top},{0});if WIDE{{hi.copy_within({from}..{top},{0});}}",
            l.base
        )
    } else {
        String::new()
    };
    format!("{copy}pc={};continue;", l.target)
}
fn bounds(m: &Module, b: BlockType) -> (usize, usize) {
    match b {
        BlockType::Empty => (0, 0),
        BlockType::Type(_) => (0, 1),
        BlockType::FuncType(i) => {
            let t = &m.types[i as usize];
            (t.params().len(), t.results().len())
        }
    }
}
#[derive(Default)]
pub(super) struct Lowered {
    pub slots: usize,
    pub function: String,
    pub shared_leaf: Option<String>,
    // Empty for functions emitted in a single code group. Otherwise the
    // function is a root dispatcher calling these independent modules.
    pub groups: Vec<String>,
}

fn check_leaf(out: &mut String, off: usize, callee: usize) -> std::fmt::Result {
    write!(
        out,
        "rt.check_leaf((base+{off}).saturating_add(N{callee}),C{callee})?;"
    )
}

fn total_integer(tag: u8) -> bool {
    matches!(tag, 0x01|0x1a..=0x1c|0x20|0x41..=0x42|0x45..=0x5a|
                    0x67..=0x6c|0x71..=0x7e|0x83..=0x8a|0xa7|0xac..=0xad|0xc0..=0xc4)
}

// Recognize single-block loops with a final i32 countdown. The body may
// affect only locals outside the separately guarded memory patterns. It
// must neither trap nor change the counter in the arithmetic case. Thus
// every leaf frame check is invariant and can run once per batch. Charge
// the first iteration in ordinary order, then prepay up to 63 more, never
// crossing the last fully funded iteration or the final backedge.
fn countdowns(
    m: &Module,
    ops: &[crate::fold::Instruction<'_>],
    starts: &std::collections::BTreeSet<usize>,
    raw: &[u8],
    locals: usize,
) -> Res<std::collections::BTreeMap<usize, String>> {
    let mut headers = std::collections::BTreeMap::new();
    if m.wide || !m.continuations.is_empty() {
        return Ok(headers);
    }
    pretest::loops(ops, starts, raw, &mut headers);
    'candidate: for (&start, &end) in starts.iter().zip(starts.iter().skip(1)) {
        if start == 0
            || end - start > 64
            || !matches!(
                ops[start - 1].0,
                Loop {
                    blockty: BlockType::Empty
                }
            )
        {
            continue;
        }
        if let [
            body @ ..,
            (
                LocalGet {
                    local_index: counter,
                },
                ..,
            ),
            (I64Const { value }, ..),
            (step, ..),
            (LocalTee { local_index }, ..),
            (I64Eqz, ..),
            (I32Eqz, ..),
            (BrIf { relative_depth: 0 }, ..),
        ] = &ops[start..end]
            && counter == local_index
            && matches!((step, *value), (I64Sub, 1) | (I64Add, -1))
            && !ops[start..end].iter().any(|it| it.3)
            && let Some(header) = bulk::header(
                m,
                body,
                *counter,
                locals + ops[end - 1].2 as usize - 1,
                true,
            )
        {
            headers.insert(start, header);
            continue;
        }
        let [
            body @ ..,
            (
                LocalGet {
                    local_index: counter,
                },
                ..,
            ),
            (I32Const { value }, ..),
            (step, ..),
            (LocalTee { local_index }, ..),
            (BrIf { relative_depth: 0 }, ..),
        ] = &ops[start..end]
        else {
            continue;
        };
        if counter != local_index
            || !matches!((step, *value), (I32Sub, 1) | (I32Add, -1))
            || ops[start..end].iter().any(|it| it.3)
        {
            continue;
        }
        let condition = locals + ops[end - 1].2 as usize - 1;
        if let Some(header) = atomic_batch::header(m, body, *counter, condition, raw, start)
            .or_else(|| bulk::header(m, body, *counter, condition, false))
        {
            headers.insert(start, header);
            continue;
        }
        let mut cost = (end - start).to_string();
        let mut checks = String::new();
        let mut after_call = None;
        for (j, (op, pos, h, _)) in body.iter().enumerate() {
            match *op {
                LocalSet { local_index } | LocalTee { local_index } if local_index != *counter => {}
                Call { function_index } if m.inline[function_index as usize].is_some() => {
                    let callee = m.inline[function_index as usize].unwrap();
                    let off = locals + *h as usize - m.sig(function_index).params().len();
                    write!(cost, "+C{callee}")?;
                    // The block entry pays through the first call. Charge
                    // subsequent segments in dispatch order so partial fuel
                    // and stack traps agree with the unbatched path.
                    if let Some(previous) = after_call.replace(j + 1) {
                        write!(checks, "rt.tick({})?;", j + 1 - previous)?;
                    }
                    check_leaf(&mut checks, off, callee)?;
                }
                // Constants, local reads, select, comparisons, bit operations,
                // non-trapping integer arithmetic and integer conversions.
                _ if total_integer(raw[*pos]) => {}
                _ => continue 'candidate,
            }
        }
        if let Some(previous) = after_call {
            write!(checks, "rt.tick({})?;", end - start - previous)?;
        }
        headers.insert(
            start,
            format!(
                "{checks}
                const PER_ITER:u64={cost};
                let remaining=(x[{counter}] as u32).wrapping_sub(1) as u64;
                let cap=(1024u64/PER_ITER).saturating_sub(1).min(63);
                let funded=remaining.min(rt.limits.fuel/PER_ITER);
                let extra=if funded>=128 && rt.can_batch_without_poll(){{funded}}else{{funded.min(cap)}};
                rt.limits.fuel-=extra*PER_ITER;
                for _ in 0..(extra+1){{"
            ),
        );
    }
    Ok(headers)
}

pub(super) fn lower(
    m: &Module,
    f: FuncToValidate<ValidatorResources>,
    body: FunctionBody,
    raw: &[u8],
    sharded: bool,
    operator_capacity: usize,
) -> Res<Lowered> {
    let id = f.index;
    let mut v = f.into_validator(Default::default());
    let mut r = body.get_binary_reader();
    v.read_locals(&mut r)?;
    let declared = v.len_locals() as usize;
    // A catch can rethrow after another guest call. Store the exception
    // handle below the operand stack so the callee cannot clobber it.
    let mut legacy = std::collections::BTreeMap::<usize, Legacy>::new();
    if m.exceptions && body.as_bytes().contains(&6) {
        for (i, op) in body
            .get_operators_reader()?
            .into_iter_with_offsets()
            .filter(|entry| !matches!(entry,Ok((_,pos)) if half_lower::padding(&m.half,*pos)))
            .enumerate()
        {
            if matches!(op?.0, Operator::Try { .. }) {
                let handle = declared + legacy.len();
                legacy.insert(
                    i + 1,
                    Legacy {
                        handle,
                        ..Legacy::default()
                    },
                );
            }
        }
    }
    let locals = declared + legacy.len();
    let mut slots = locals;
    let mut ops = Vec::with_capacity(operator_capacity);
    let mut labels = Labels::new(Label {
        count: m.sig(id).results().len(),
        base: locals,
        ..Label::default()
    });
    let mut stack = vec![0];
    let mut starts = std::collections::BTreeSet::from([0]);
    let mut inline_returns = Vec::new();
    let mut reader = body.get_operators_reader()?;
    let mut dead_depth = None;
    while !reader.eof() {
        let (op, pos) = reader.read_with_offset()?;
        if m.relaxed_dead_code {
            let depth = v.control_stack_height();
            if dead_depth.is_some_and(|d| {
                depth < d || (depth == d && matches!(op, Else | Operator::Catch { .. } | CatchAll))
            }) {
                dead_depth = None;
            }
            if v.get_control_frame(0).is_some_and(|f| f.unreachable) || dead_depth.is_some() {
                // Reset only the operand stack of this dead frame. The actual
                // operation still goes through the validator for immediate,
                // local, tag, mutability and index checks.
                v.op(pos, &Unreachable)?;
                dead_depth.get_or_insert(depth);
                if matches!(op, Else | Operator::Catch { .. } | CatchAll)
                    && dead_depth == Some(depth)
                {
                    dead_depth = None;
                }
            }
        }
        let depth = v.operand_stack_height();
        slots = slots.max(locals + depth as usize);
        let dead = v.get_control_frame(0).is_some_and(|x| x.unreachable);
        v.op(pos, &op)?;
        if matches!(op, Nop) && half_lower::padding(&m.half, pos) {
            continue;
        }
        let i = ops.len();
        match &op {
            Operator::TryTable {
                try_table: wasmparser::TryTable { ty: blockty, .. },
            }
            | Try { blockty }
            | If { blockty }
            | Block { blockty }
            | Loop { blockty } => {
                let (p, n) = bounds(m, *blockty);
                stack.push(i + 1);
                let loop_ = matches!(op, Loop { .. });
                let base = locals + v.get_control_frame(0).unwrap().height;
                labels.insert(
                    i + 1,
                    Label {
                        base,
                        count: if loop_ { p } else { n },
                        target: if loop_ { i + 1 } else { 0 },
                        otherwise: 0,
                    },
                )?;
                if loop_ || matches!(op, If { .. }) {
                    starts.insert(i + 1);
                }
            }
            Else => {
                labels[*stack.last().unwrap()].otherwise = i + 1;
                starts.insert(i + 1);
            }
            Operator::Catch { .. } | CatchAll => {
                let owner = *stack.last().ok_or("missing catch owner")?;
                let tag = if let Operator::Catch { tag_index } = op {
                    Some(tag_index)
                } else {
                    None
                };
                legacy
                    .get_mut(&owner)
                    .ok_or("missing legacy try")?
                    .catches
                    .push((i, tag));
                starts.insert(i + 1);
            }
            End | Delegate { .. } => {
                if let Delegate { relative_depth } = op {
                    let owner = *stack.last().ok_or("missing delegate owner")?;
                    if relative_depth > 0 {
                        let skip = stack[stack.len() - 1 - relative_depth as usize];
                        legacy.get_mut(&owner).ok_or("missing legacy try")?.skip = Some((i, skip));
                    }
                }
                let l = &mut labels[stack.pop().unwrap()];
                if l.target == 0 {
                    l.target = if stack.is_empty() { i } else { i + 1 };
                    starts.insert(l.target);
                }
                if l.otherwise == 0 {
                    l.otherwise = l.target
                }
            }
            Call { function_index } if m.inline[*function_index as usize].is_some() => {
                inline_returns.push((*starts.last().unwrap(), i + 1));
            }
            Call { .. }
            | CallIndirect { .. }
            | Suspend { .. }
            | Resume { .. }
            | ResumeThrow { .. }
            | ResumeThrowRef { .. }
            | Switch { .. }
            | CallRef { .. }
            | BrOnNull { .. }
            | BrOnNonNull { .. }
            | BrOnCastDescEq { .. }
            | BrOnCastDescEqFail { .. }
            | BrOnCast { .. }
            | BrOnCastFail { .. }
            | BrIf { .. } => {
                starts.insert(i + 1);
            }
            _ => {}
        }
        ops.push((op, pos as usize, depth, dead));
    }
    reader.finish()?;
    let mut batches = countdowns(m, &ops, &starts, raw, locals)?;
    if let Some((entry, header)) = pretest::tail(m, id, &ops, &starts, raw)
        && (m.sig(id).params().len()..declared)
            .all(|j| !v.get_local_type(j as u32).unwrap().is_reference_type())
    {
        batches.insert(entry, header);
    }
    // Substitution must preserve the checkpoint after each call. Only
    // verified pure countdowns can move these charges to the batch header.
    for (entry, resume) in inline_returns {
        if !batches.contains_key(&entry) {
            starts.insert(resume);
        }
    }
    if !half_lower::affected(&m.half, &body) {
        crate::fold::simplify(&mut ops, &starts, raw);
    }
    if !stack.is_empty() {
        return Err("missing function end".into());
    }
    let slots = slots.max(locals + m.sig(id).results().len());
    let mut handlers = Vec::new();
    let leaf = m.inline[id as usize].is_some();
    if leaf {
        // A leaf has no internal branch targets. Its final End can share
        // the straight-line body. Keep the original two fuel charges on entry.
        starts.remove(&(ops.len() - 1));
    }
    let attr = if leaf {
        "#[inline(always)]"
    } else if !m.hot.is_empty() && !m.hot.contains(&(id as usize)) {
        "#[cold]"
    } else {
        ""
    };
    let mut s = String::new();
    if !sharded || !leaf {
        write!(s, "const N{id}:usize={slots};")?;
    }
    write!(
        s,
        "{attr}pub fn f{id}(rt:&mut Runtime,x:&mut [u64],hi:&mut [u64],mut pc:usize,base:usize)->Result<Step,Trap>{{if x.len()!={slots}{{return Err(Trap::StackOverflow)}}"
    )?;
    // Large interpreter loops otherwise become one giant Rust MIR body.
    // Keep inter-block jumps local when possible, and return a continuation
    // only when crossing between fragments of the same guest activation.
    const FRAGMENT: usize = 384;
    let split = ops.len() > FRAGMENT * 2;
    // Only straight-line bodies have predictable fragment boundaries.
    let relocations = if split && starts.iter().all(|&i| i == 0 || i == ops.len() - 1) {
        relocations::plan(m, &ops, FRAGMENT)?
    } else {
        Default::default()
    };
    let mut skip_until = 0;
    let windows = spans::plan(m, &ops, &starts, raw, split);
    let finish = if split { "done" } else { "Ok" };
    let mut fragments = Vec::new();
    let mut first = 0;
    let mut code = String::new();
    let mut block = String::new();
    let mut start = 0;
    let mut terminated = false;
    let mut cost = 0;
    let mut batch_first_cost = None;
    // After br_if or if, the next instruction has only its fallthrough predecessor,
    // except for the final End shared by all function returns. Preserve
    // the original tick at each join without re-entering the dispatcher.
    let final_end = ops.len() - 1;
    let mut expressions = expressions::Expressions::default();
    let mut fallthrough = false;
    let mut in_chain = false;
    stack.push(0);
    for (i, (op, pos, depth, dead)) in ops.into_iter().enumerate() {
        let h = locals + depth as usize;
        if i != 0 && (starts.contains(&i) || (split && i - start >= FRAGMENT && !terminated)) {
            expressions.flush(&mut block)?;
            if !terminated && !fallthrough {
                writeln!(block, "pc={i};")?
            }
            let batch = batches.get(&start).map_or("", String::as_str);
            if !in_chain {
                write!(code, "{start}=>{{")?;
            }
            let charge = batch_first_cost.take().unwrap_or(cost);
            if m.capi_trace {
                write!(code, "rt.trace_pc={start};")?;
            }
            writeln!(code, "rt.tick({charge})?;{batch}{block}")?;
            if !fallthrough {
                code.push_str("},");
            }
            in_chain = fallthrough;
            fallthrough = false;
            if split && i - first >= FRAGMENT {
                fragments.push((first, start, std::mem::take(&mut code)));
                first = i;
            }
            block.clear();
            terminated = false;
            start = i;
            cost = 0;
        }
        let outer = stack.len() == 1;
        let cur = *stack.last().unwrap();
        match &op {
            Operator::TryTable { try_table } => {
                let end = labels[i + 1].target;
                let mut cases = String::new();
                for catch in &try_table.catches {
                    use wasmparser::Catch::*;
                    let (tag, depth, reference) = match *catch {
                        One { tag, label } => (Some(m.tag_ids[tag as usize]), label, false),
                        OneRef { tag, label } => (Some(m.tag_ids[tag as usize]), label, true),
                        All { label } => (None, label, false),
                        AllRef { label } => (None, label, true),
                    };
                    let dest = labels[stack[stack.len() - 1 - depth as usize]];
                    let base = dest.base;
                    let target = dest.target;
                    let copy = dest.count - usize::from(reference);
                    let test = tag.map_or_else(
                        || "true".to_owned(),
                        |tag| format!("rt.same_tag(ex.tag,{tag})"),
                    );
                    write!(cases, "if {test}{{")?;
                    if copy > 0 {
                        write!(
                            cases,
                            "if ex.low.len()!={copy}{{return Err(Trap::InvalidException)}}x[{base}..{}].copy_from_slice(&ex.low);if WIDE{{hi[{base}..{}].copy_from_slice(&ex.high);}}",
                            base + copy,
                            base + copy
                        )?;
                    }
                    if reference {
                        write!(cases, "x[{}]=handle;", base + copy)?
                    }
                    write!(cases, "pc={target};break 'caught;}}")?;
                }
                if !cases.is_empty() {
                    handlers.push(format!("if pc>{} && pc<{end}{{{cases}}}", i + 1));
                }
                stack.push(i + 1);
            }
            Try { .. } => {
                let region = legacy.get(&(i + 1)).ok_or("missing try metadata")?;
                handlers.push(region.handler(m, i + 1, labels[i + 1].base)?);
                stack.push(i + 1);
            }
            Block { .. } | If { .. } | Loop { .. } => stack.push(i + 1),
            End | Delegate { .. } => {
                stack.pop();
            }
            _ => {}
        }
        if terminated || (dead && !matches!(op, End)) {
            continue;
        }
        cost += 1;
        if i == 0 {
            for j in m.sig(id).params().len()..declared {
                if v.get_local_type(j as u32).unwrap().is_reference_type() {
                    writeln!(block, "x[{j}]=u64::MAX;")?
                }
            }
        }
        if i < skip_until {
            continue;
        }
        if !relocations.is_empty()
            && let Some((len, code)) = relocations.get(&i)
        {
            expressions.flush(&mut block)?;
            block.push_str(code);
            skip_until = i + len;
            continue;
        }
        let a = h.saturating_sub(1);
        let b = h.saturating_sub(2);
        let c = h.saturating_sub(3);
        let tag = raw[pos];
        let label = |depth: u32| labels[stack[stack.len() - 1 - depth as usize]];
        let out = &mut block;
        if matches!(tag,0x91..=0x95|0x9f..=0xa3|0xb2..=0xbb)
            && let Some(&(code, _)) = m.half.get(&pos)
        {
            expressions.flush(out)?;
            let dst = if matches!((code-128)%20,1..=4|6..=9) {
                b
            } else {
                a
            };
            writeln!(out, "x[{dst}]=rounding::eval({code},x[{dst}],x[{a}]);")?;
            continue;
        }
        if tag == 1 && m.half.contains_key(&pos) {
            block.push_str("std::hint::spin_loop();");
            continue;
        }
        if expressions.emit(out, &op, tag, h, m.wide)? {
            continue;
        }
        if m.capi_trace && !leaf {
            write!(out, "rt.trace_pc={i};")?;
        }
        if !m.half.is_empty()
            && let Some(&(op, lane)) = m.half.get(&pos)
        {
            if op >= 0x120 {
                crate::half_lower::emit(out, op, lane, h)?;
            } else {
                let mut reader = BinaryReader::new(&raw[pos + 1..], 0);
                let (mem, _, offset, array) = memory_operand(m, &mut reader)?;
                let store = op == 0x31;
                let addr = if store { b } else { a };
                let val = format!("half::narrow(f32::from_bits(x[{a}] as u32) as f64) as u64");
                let expr = if let Some((bytes, shared)) = array {
                    let cmd = if store {
                        format!("Runtime::store_to(bytes,0x3b,0,0,{val})")
                    } else {
                        "Runtime::load_from(bytes,0x2f,0,0)".into()
                    };
                    format!(
                        "rt.entities({shared},|rt|rt.heap.array_bytes(x[{}],{bytes},x[{addr}],{offset},{store},|bytes|{cmd}))?",
                        addr - 1
                    )
                } else if store {
                    format!("{mem}.store(0x3b,x[{addr}],{offset},{val})?")
                } else {
                    format!("{mem}.load(0x2f,x[{addr}],{offset})?")
                };
                if store {
                    writeln!(out, "{expr};")?;
                } else {
                    writeln!(
                        out,
                        "x[{}]=half::widen({expr} as u16).to_bits() as u64;",
                        addr - usize::from(array.is_some())
                    )?;
                }
            }
            continue;
        }
        let guard = entities::guard(m, &op, h);
        if let Some(ref shared) = guard {
            write!(out, "rt.entities({shared},|rt|{{")?;
        }
        match op {
            Nop
            | Block { .. }
            | Loop { .. }
            | Drop
            | Operator::TryTable { .. }
            | Try { .. }
            | Delegate { .. } => {}
            ContNew { cont_type_index: t } => {
                let sig = m.canonical(m.continuations[&t]);
                writeln!(
                    out,
                    "if x[{a}]==u64::MAX{{return Err(Trap::NullReference)}} x[{a}]=rt.fibers.new_func(indirect_at(x[{a}],{sig},rt)?,rt.limits.max_stack_values.saturating_sub(base+x.len()))?;"
                )?;
            }
            ContBind {
                argument_index,
                result_index,
            } => {
                let arity = |t| m.types[m.continuations[&t] as usize].params().len();
                let lo = a - (arity(argument_index) - arity(result_index));
                writeln!(
                    out,
                    "x[{lo}]=rt.fibers.bind(x[{a}],&x[{lo}..{a}],if WIDE{{&hi[{lo}..{a}]}}else{{&[]}},WIDE,rt.limits.max_stack_values.saturating_sub(base+x.len()))?;"
                )?;
            }
            Resume {
                cont_type_index,
                ref resume_table,
            }
            | ResumeThrowRef {
                cont_type_index,
                ref resume_table,
            }
            | ResumeThrow {
                cont_type_index,
                ref resume_table,
                ..
            } => {
                let reference = matches!(op, ResumeThrowRef { .. });
                let (count, throw) = if reference {
                    (1, None)
                } else if let ResumeThrow { tag_index: t, .. } = op {
                    (
                        m.types[m.tags[t as usize] as usize].params().len(),
                        Some(m.tag_ids[t as usize]),
                    )
                } else {
                    (
                        m.types[m.continuations[&cont_type_index] as usize]
                            .params()
                            .len(),
                        None,
                    )
                };
                let mut hs = String::new();
                for handler in &resume_table.handlers {
                    match *handler {
                        Handle::OnLabel { tag, label: depth } => {
                            let l = label(depth);
                            write!(
                                hs,
                                "fibers::Handler::Label({},{},{}),",
                                m.tag_ids[tag as usize], l.base, l.target
                            )?;
                        }
                        Handle::OnSwitch { tag } => {
                            write!(hs, "fibers::Handler::Switch({}),", m.tag_ids[tag as usize])?
                        }
                    }
                }
                write!(
                    out,
                    "return {finish}(Step::Transfer(&fibers::Transfer::Resume{{lo:{},count:{count},pc:{},handlers:&[{hs}],reference:{reference},throw:{throw:?}}}));",
                    a - count,
                    i + 1
                )?;
                terminated = true;
            }
            Suspend { tag_index: t } => {
                let count = m.types[m.tags[t as usize] as usize].params().len();
                write!(
                    out,
                    "return {finish}(Step::Transfer(&fibers::Transfer::Suspend{{lo:{},count:{count},pc:{},tag:{}}}));",
                    h - count,
                    i + 1,
                    m.tag_ids[t as usize]
                )?;
                terminated = true;
            }
            Switch {
                cont_type_index,
                tag_index: t,
            } => {
                let count = m.types[m.continuations[&cont_type_index] as usize]
                    .params()
                    .len()
                    - 1;
                write!(
                    out,
                    "return {finish}(Step::Transfer(&fibers::Transfer::Switch{{lo:{},count:{count},pc:{},tag:{}}}));",
                    a - count,
                    i + 1,
                    m.tag_ids[t as usize]
                )?;
                terminated = true;
            }
            Rethrow { relative_depth } => {
                let owner = stack[stack.len() - 1 - relative_depth as usize];
                let handle = legacy.get(&owner).ok_or("missing rethrow target")?.handle;
                write!(out, "return {finish}(Step::Throw(x[{handle}],{}));", i + 1)?;
                terminated = true;
            }
            Throw { tag_index } => {
                let count = m.types[m.tags[tag_index as usize] as usize].params().len();
                let tag_index = m.tag_ids[tag_index as usize];
                let from = h - count;
                write!(
                    out,
                    "let ex=rt.throw({tag_index},&x[{from}..{h}],if WIDE{{&hi[{from}..{h}]}}else{{&[]}})?;return {finish}(Step::Throw(ex,{}));",
                    i + 1
                )?;
                terminated = true;
            }
            ThrowRef => {
                write!(
                    out,
                    "if x[{a}]==u64::MAX{{return Err(Trap::NullReference)}}return {finish}(Step::Throw(x[{a}],{}));",
                    i + 1
                )?;
                terminated = true
            }

            End if outer && leaf => {
                let n = m.sig(id).results().len();
                let body_cost = cost - 1;
                write!(
                    s,
                    "if pc!=0{{return Err(Trap::Unreachable)}}rt.tick({body_cost})?;leaf{id}(x);rt.tick(1)?;Ok(Step::Return)}}"
                )?;
                let mut shared_leaf =
                    sharded.then(|| format!("#[doc(hidden)]pub const N{id}:usize={slots};"));
                let visibility = if sharded { "#[doc(hidden)]pub " } else { "" };
                let destination = shared_leaf.as_mut().unwrap_or(&mut s);
                write!(
                    destination,
                    "{visibility}const C{id}:u64={cost};#[inline(always)]{visibility}fn leaf{id}(x:&mut[u64]){{let hi:&mut [u64]=&mut [];{block}"
                )?;
                if n > 0 {
                    write!(destination, "x.copy_within({locals}..{},0);", locals + n)?;
                }
                destination.push_str("}\n");
                return Ok(Lowered {
                    slots,
                    function: s,
                    shared_leaf,
                    groups: Vec::new(),
                });
            }
            End if outer => {
                let n = m.sig(id).results().len();
                if n > 0 {
                    writeln!(
                        out,
                        "x.copy_within({locals}..{0},0);if WIDE{{hi.copy_within({locals}..{0},0);}}",
                        locals + n
                    )?
                }
                write!(out, "return {finish}(Step::Return);")?;
                terminated = true;
            }
            End => {}
            If { .. } => {
                fallthrough = !split && i + 1 < final_end;
                write!(
                    out,
                    "if x[{a}] as u32==0{{pc={};continue;}}",
                    labels[i + 1].otherwise
                )?
            }
            Else | Operator::Catch { .. } | CatchAll => {
                write!(out, "pc={};continue;", labels[cur].target)?;
                terminated = true
            }
            Unreachable => {
                out.push_str("return Err(Trap::Unreachable);");
                terminated = true
            }
            Br { relative_depth } => {
                if batches.contains_key(&start) {
                    out.push('}');
                }
                out.push_str(&jump(label(relative_depth), h));
                terminated = true
            }
            BrIf { relative_depth } => {
                fallthrough = !split && i + 1 < final_end;
                if batches.contains_key(&start) {
                    out.push('}');
                }
                write!(
                    out,
                    "if x[{a}] as u32!=0{{{}}}",
                    jump(label(relative_depth), a)
                )?
            }
            Operator::BrTable { targets } => {
                // A single br_table can dominate the size of a generated function.
                // Adjacent equal depths share a jump. Default entries need no arm.
                let default = targets.default();
                let mut iter = targets.targets().enumerate().peekable();
                let mut has_arms = false;
                while let Some((first, depth)) = iter.next() {
                    let depth = depth?;
                    if depth == default {
                        continue;
                    }
                    if !has_arms {
                        write!(out, "match x[{a}] as u32{{")?;
                        has_arms = true;
                    }
                    let mut last = first;
                    let target = Some(&depth);
                    while let Some((i, _)) = iter.next_if(|(_, d)| d.as_ref().ok() == target) {
                        last = i;
                    }
                    write!(out, "{first}")?;
                    if last != first {
                        write!(out, "..={last}")?;
                    }
                    write!(out, "=>{{{}}},", jump(label(depth), a))?;
                }
                if has_arms {
                    write!(out, "_=>{{{}}}}}", jump(label(default), a))?;
                } else {
                    out.push_str(&jump(label(default), a));
                }
                terminated = true
            }
            Return => {
                out.push_str(&jump(labels[0], h));
                terminated = true
            }
            Call { function_index } if m.constructors.contains_key(&function_index) => {
                m.constructors[&function_index].emit(m, h, out)?;
            }
            Call { function_index } if m.inline[function_index as usize].is_some() => {
                let callee = m.inline[function_index as usize].unwrap();
                let sig = m.sig(function_index);
                let p = sig.params().len();
                let n = sig.results().len();
                let off = h - p;
                if batches.contains_key(&start) {
                    batch_first_cost.get_or_insert(cost);
                } else {
                    check_leaf(out, off, callee)?;
                    fallthrough = !split && i + 1 < final_end;
                }
                write!(
                    out,
                    "{{
                let mut tmp=[0u64;N{callee}];
                tmp[..{p}].copy_from_slice(&x[{off}..{h}]);
                leaf{callee}(&mut tmp);
                x[{off}..{}].copy_from_slice(&tmp[..{n}]);
                }}",
                    off + n
                )?;
            }
            ReturnCall { function_index } if function_index == id && m.continuations.is_empty() => {
                // An explicit self-tail call reuses exactly this frame. Reset
                // its locals and scratch registers just like a fresh entry.
                let p = m.sig(id).params().len();
                let off = h - p;
                let batched = batches.contains_key(&start);
                if batched && p <= 16 {
                    // The operand stack starts above all parameters. Express
                    // short disjoint moves directly so LLVM can carry values
                    // in registers across successive trips.
                    for j in 0..p {
                        writeln!(out, "x[{j}]=x[{}];", off + j)?;
                    }
                } else if p != 0 {
                    writeln!(out, "x.copy_within({off}..{h},0);")?;
                    if m.wide {
                        writeln!(out, "hi.copy_within({off}..{h},0);")?;
                    }
                }
                if batched {
                    // The validated body never reads scratch slots before
                    // defining them. Clear scratch on exit from the batch.
                    writeln!(out, "x[{p}..{declared}].fill(0);}}x[{declared}..].fill(0);")?;
                } else {
                    writeln!(out, "x[{p}..].fill(0);")?;
                }
                if m.wide {
                    writeln!(out, "hi[{p}..].fill(0);")?;
                }
                let entries = if batched { "extra+1" } else { "1" };
                writeln!(
                    out,
                    "if let Some(n)=rt.function_counts.get_mut({id}){{*n=n.saturating_add({entries});}}pc=0;continue;"
                )?;
                terminated = true;
            }
            Call { function_index } | ReturnCall { function_index } => {
                let off = h - m.sig(function_index).params().len();
                if tag == 0x12 {
                    write!(out, "return {finish}(Step::Tail({function_index},{off}));")?
                } else {
                    write!(
                        out,
                        "return {finish}(Step::Call({function_index},{off},{}));",
                        i + 1
                    )?
                }
                terminated = true
            }
            CallIndirect {
                type_index,
                table_index,
            }
            | ReturnCallIndirect {
                type_index,
                table_index,
            } => {
                let off = a - m.types[type_index as usize].params().len();
                let get = format!("rt.table_get_at({table_index},x[{a}])");
                let source = if m.shared_tables.contains(&(table_index as usize)) {
                    format!("rt.entities(false,|rt|{get})")
                } else {
                    get
                };
                write!(
                    out,
                    "let dest=indirect_at({source}?,{},rt)?;",
                    m.canonical(type_index)
                )?;
                if tag == 0x13 {
                    write!(out, "return {finish}(Step::Tail(dest,{off}));")?
                } else {
                    write!(out, "return {finish}(Step::Call(dest,{off},{}));", i + 1)?
                }
                terminated = true
            }
            CallRef { type_index } | ReturnCallRef { type_index } => {
                let off = a - m.types[type_index as usize].params().len();
                write!(
                    out,
                    "let dest=indirect_at(x[{a}],{},rt)?;",
                    m.canonical(type_index)
                )?;
                if tag == 0x15 {
                    write!(out, "return {finish}(Step::Tail(dest,{off}));")?
                } else {
                    write!(out, "return {finish}(Step::Call(dest,{off},{}));", i + 1)?
                }
                terminated = true
            }
            RefAsNonNull => write!(
                out,
                "if x[{a}]==u64::MAX{{return Err(Trap::UninitializedElement)}}"
            )?,
            BrOnNull { relative_depth } => write!(
                out,
                "if x[{a}]==u64::MAX{{{}}}",
                jump(label(relative_depth), a)
            )?,
            BrOnNonNull { relative_depth } => write!(
                out,
                "if x[{a}]!=u64::MAX{{{}}}",
                jump(label(relative_depth), h)
            )?,
            Select | TypedSelect { .. } => writeln!(
                out,
                "if x[{a}] as u32==0{{x[{c}]=x[{b}];if WIDE{{hi[{c}]=hi[{b}];}}}}"
            )?,
            LocalGet { local_index } => writeln!(
                out,
                "x[{h}]=x[{local_index}];if WIDE{{hi[{h}]=hi[{local_index}];}}"
            )?,
            LocalSet { local_index } | LocalTee { local_index } => writeln!(
                out,
                "x[{local_index}]=x[{a}];if WIDE{{hi[{local_index}]=hi[{a}];}}"
            )?,
            GlobalGet { global_index } if m.bound_global(global_index as usize) => writeln!(
                out,
                "let g=rt.decode_global({global_index},*rt.bound_global({global_index}).ok_or(Trap::UnknownImport)?.lock().map_err(|_|Trap::ResourceLimitExceeded)?);x[{h}]=g as u64;if WIDE{{hi[{h}]=(g>>64) as u64;}}"
            )?,
            GlobalGet { global_index } => writeln!(
                out,
                "x[{h}]=rt.globals[{global_index}];if WIDE{{hi[{h}]=rt.high_globals[{global_index}];}}"
            )?,
            GlobalSet { global_index } => {
                // Scalar producers can reuse a slot whose upper half still holds SIMD bits.
                let index = global_index as usize;
                let vector = m.global_types[index].content_type == ValType::V128;
                if m.bound_global(index) {
                    let mut value = format!("x[{a}] as u128");
                    if vector {
                        write!(value, " | ((hi[{a}] as u128)<<64)")?;
                    }
                    writeln!(
                        out,
                        "*rt.bound_global({index}).ok_or(Trap::UnknownImport)?.lock().map_err(|_|Trap::ResourceLimitExceeded)?=rt.encode_global({index},{value})?;"
                    )?;
                } else {
                    writeln!(out, "rt.globals[{index}]=x[{a}];")?;
                    if vector {
                        writeln!(out, "rt.high_globals[{index}]=hi[{a}];")?;
                    } else if m.wide {
                        writeln!(out, "rt.high_globals[{index}]=0;")?;
                    }
                }
            }
            F32Const { value } => writeln!(out, "x[{h}]={};", value.bits())?,
            F64Const { value } => writeln!(out, "x[{h}]={};", value.bits())?,
            RefNull { .. } => writeln!(out, "x[{h}]=u64::MAX;")?,
            RefIsNull => writeln!(out, "x[{a}]=(x[{a}]==u64::MAX) as u64;")?,
            RefFunc { function_index } => writeln!(out, "x[{h}]={function_index};")?,
            I64Add128 | I64Sub128 => {
                let lo = h - 4;
                let meth = if matches!(op, I64Add128) {
                    "wrapping_add"
                } else {
                    "wrapping_sub"
                };
                writeln!(
                    out,
                    "{{let z=(x[{lo}] as u128 | ((x[{c}] as u128)<<64)).{meth}(x[{b}] as u128 | ((x[{a}] as u128)<<64));x[{lo}]=z as u64;x[{c}]=(z>>64) as u64;}}"
                )?;
            }
            I64MulWideS | I64MulWideU => {
                let cast = if matches!(op, I64MulWideS) {
                    "as i64 as i128"
                } else {
                    "as u128"
                };
                writeln!(
                    out,
                    "{{let z=(x[{b}] {cast})*(x[{a}] {cast});x[{b}]=z as u64;x[{a}]=(z>>64) as u64;}}"
                )?;
            }
            MemoryDiscard { mem } => writeln!(out, "{}.discard(x[{b}],x[{a}])?;", memory(mem))?,
            MemorySize { mem } => writeln!(out, "x[{h}]={}.size();", memory(mem))?,
            MemoryGrow { mem } => writeln!(out, "x[{a}]=rt.grow_at({mem},x[{a}]);")?,
            MemoryFill { mem } => {
                writeln!(out, "{}.memory_fill(x[{c}],x[{b}],x[{a}])?;", memory(mem))?
            }
            MemoryCopy { dst_mem, src_mem } => writeln!(
                out,
                "rt.copy_between({dst_mem},{src_mem},x[{c}],x[{b}],x[{a}])?;"
            )?,
            MemoryInit { data_index, mem } => {
                writeln!(out, "rt.init_at({mem},{data_index},x[{c}],x[{b}],x[{a}])?;")?
            }
            DataDrop { data_index } => writeln!(out, "rt.data[{data_index}]=&[];")?,
            TableSize { table } => writeln!(out, "x[{h}]=rt.table_size_at({table});")?,
            TableGrow { table } => {
                writeln!(out, "x[{b}]=rt.table_grow_at({table},x[{b}],x[{a}]);")?;
                if m.table64[table as usize] {
                    writeln!(out, "if x[{b}]==u32::MAX as u64{{x[{b}]=u64::MAX}}")?;
                }
            }
            TableGet { table } => writeln!(out, "x[{a}]=rt.table_get_at({table},x[{a}])?;")?,
            TableSet { table } => writeln!(out, "rt.table_set_at({table},x[{b}],x[{a}])?;")?,
            TableFill { table } => {
                writeln!(out, "rt.table_fill_at({table},x[{c}],x[{b}],x[{a}])?;")?
            }
            TableCopy {
                dst_table,
                src_table,
            } => writeln!(
                out,
                "rt.table_copy_between({dst_table},{src_table},x[{c}],x[{b}],x[{a}])?;"
            )?,
            Operator::TableInit { elem_index, table } => writeln!(
                out,
                "rt.table_init_at({table},{elem_index},x[{c}],x[{b}],x[{a}])?;"
            )?,
            ElemDrop { elem_index } => writeln!(
                out,
                "rt.elements[{elem_index}]=std::borrow::Cow::Borrowed(&[]);"
            )?,
            _ if (0x28..=0x3e).contains(&tag) => {
                let mut r = BinaryReader::new(&raw[pos + 1..], pos as u64 + 1);
                let (mem, shared, offset, array) = memory_operand(m, &mut r)?;
                if let Some(window) = windows.get(&i) {
                    let first = window.first;
                    if i == first {
                        let address = if tag < 0x36 { a } else { b };
                        writeln!(
                            out,
                            "let span{first}=Runtime::checked_window(&mut {mem}.memory,x[{address}],{},{})?;",
                            window.low, window.len
                        )?;
                    }
                    let delta = offset - window.low;
                    if tag == 0x28 {
                        writeln!(
                            out,
                            "x[{a}]=Runtime::load_u32_from(span{first},0,{delta})?;"
                        )?;
                    } else if tag == 0x36 {
                        writeln!(out, "Runtime::store_u32_to(span{first},0,{delta},x[{a}])?;")?;
                    } else if tag < 0x36 {
                        writeln!(
                            out,
                            "x[{a}]=Runtime::load_from(span{first},{tag},0,{delta})?;"
                        )?;
                    } else {
                        writeln!(
                            out,
                            "Runtime::store_to(span{first},{tag},0,{delta},x[{a}])?;"
                        )?;
                    }
                } else if let Some((width, shared)) = array {
                    if shared {
                        out.push_str("rt.entities(true,|rt|{");
                    }
                    if tag < 0x36 {
                        writeln!(
                            out,
                            "x[{b}]=rt.heap.array_bytes(x[{b}],{width},x[{a}],{offset},false,|bytes|Runtime::load_from(bytes,{tag},0,0))?;"
                        )?;
                    } else {
                        writeln!(
                            out,
                            "rt.heap.array_bytes(x[{c}],{width},x[{b}],{offset},true,|bytes|Runtime::store_to(bytes,{tag},0,0,x[{a}]))?;"
                        )?;
                    }
                    if shared {
                        out.push_str("Ok(())})?;");
                    }
                } else {
                    // The memory's sharing mode is fixed by the module. Keep
                    // synchronization out of private scalar loads and stores.
                    let operation = match (tag < 0x36, shared) {
                        (true, true) => format!("{mem}.load("),
                        (true, false) => format!("Runtime::load_from(&{mem}.memory,"),
                        (false, true) => format!("{mem}.store("),
                        (false, false) => format!("Runtime::store_to(&mut {mem}.memory,"),
                    };
                    if tag < 0x36 {
                        writeln!(out, "x[{a}]={operation}{tag},x[{a}],{offset})?;")?
                    } else {
                        writeln!(out, "{operation}{tag},x[{b}],{offset},x[{a}])?;")?
                    }
                }
            }
            _ if matches!(tag,0x45|0x50|0x67..=0x69|0x79..=0x7b|0x8b..=0x91|0x99..=0x9f|0xa7..=0xc4) => {
                writeln!(out, "x[{a}]=unary({tag},x[{a}])?;")?
            }
            _ if (0x45..=0xa6).contains(&tag) => {
                writeln!(out, "x[{b}]=binary({tag},x[{b}],x[{a}])?;")?
            }
            BrOnCastDescEq {
                relative_depth,
                to_ref_type,
                ..
            }
            | BrOnCastDescEqFail {
                relative_depth,
                to_ref_type,
                ..
            } => {
                let invert = if matches!(op, BrOnCastDescEqFail { .. }) {
                    "!"
                } else {
                    ""
                };
                writeln!(
                    out,
                    "if {invert}rt.entities(gc::is_shared(x[{a}]),|rt|rt.heap.matches_descriptor(x[{b}],x[{a}],{}))?{{{}}}",
                    to_ref_type.is_nullable(),
                    jump(label(relative_depth), h - 1)
                )?;
            }
            BrOnCast {
                relative_depth,
                to_ref_type,
                ..
            }
            | BrOnCastFail {
                relative_depth,
                to_ref_type,
                ..
            } => {
                let check =
                    crate::objects::test(m, to_ref_type.heap_type(), a, to_ref_type.is_nullable())?;
                let check = if m.shared_types.contains(&true) {
                    format!("rt.entities(gc::is_shared(x[{a}]),|rt|Ok({check}))?")
                } else {
                    check
                };
                let condition = if matches!(op, BrOnCastFail { .. }) {
                    format!("!({check})")
                } else {
                    check
                };
                writeln!(out, "if {condition}{{{}}}", jump(label(relative_depth), h))?;
            }
            _ if tag == 0xfb || tag == 0xd3 => crate::objects::lower(m, &op, h, out)?,
            _ if tag == 0xfe => atomic(m, out, &raw[pos + 1..], h)?,
            _ if tag == 0xfd => vector(m, out, &raw[pos + 1..], h)?,
            _ if tag == 0xfc && raw[pos + 1] & 127 < 8 => {
                writeln!(out, "x[{a}]=unary({},x[{a}])?;", 197 + (raw[pos + 1] & 127))?
            }
            _ => return Err(format!("unsupported operator {op:?} at byte {pos}").into()),
        }
        if guard.is_some() {
            writeln!(out, "Ok(())}})?;")?;
        }
    }
    if m.exceptions && handlers.is_empty() {
        s.push_str("if let Some(handle)=rt.pending.take(){return Ok(Step::Unwind(handle))}");
    } else if m.exceptions {
        s.push_str("if let Some(handle)=rt.pending.take(){let ex=rt.exception(handle)?;'caught:{");
        for h in handlers.iter().rev() {
            s.push_str(h)
        }
        s.push_str("return Ok(Step::Unwind(handle));}}");
    }
    write!(code, "{start}=>{{")?;
    if m.capi_trace {
        write!(code, "rt.trace_pc={start};")?;
    }
    writeln!(code, "rt.tick({cost})?;{block}}},")?;
    let mut groups = Vec::new();
    if split {
        fragments.push((first, start, code));
        // Group the fragments of unusually large functions across code
        // crates. Only the dispatcher in the root depends on the groups.
        // Direct integer leaf helpers are available through igata_support.
        const GROUP_BYTES: usize = 180_000;
        const FLOW: &str = "type Flow=core::ops::ControlFlow<Step,usize>;fn done(step:Step)->Result<Flow,Trap>{Ok(Flow::Break(step))}";
        let distribute =
            sharded && fragments.iter().map(|f| f.2.len()).sum::<usize>() > GROUP_BYTES * 2;
        s.push_str(FLOW);
        let mut dispatch = String::new();
        let mut chunk = String::new();
        for (a, b, arms) in fragments {
            let (out, visibility) = if distribute {
                if chunk.len() >= GROUP_BYTES {
                    chunk.push('}');
                    groups.push(std::mem::take(&mut chunk));
                }
                if chunk.is_empty() {
                    writeln!(
                        chunk,
                        "pub mod blocks_{id}_{} {{use igata_support::*;{FLOW}",
                        groups.len()
                    )?;
                }
                write!(dispatch, "{a}..={b}=>blocks_{id}_{}::", groups.len())?;
                (&mut chunk, "pub ")
            } else {
                write!(dispatch, "{a}..={b}=>")?;
                (&mut s, "")
            };
            writeln!(
                out,
                "#[inline(never)]{visibility}fn fragment_{a}(rt:&mut Runtime,x:&mut [u64],hi:&mut [u64],mut pc:usize,base:usize)->Result<Flow,Trap>{{loop{{match pc{{{arms} _ if ({a}..={b}).contains(&pc)=>return Err(Trap::Unreachable),_=>return Ok(Flow::Continue(pc))}}}}}}"
            )?;
            writeln!(dispatch, "fragment_{a}(rt,x,hi,pc,base)?,")?;
        }
        if !chunk.is_empty() {
            chunk.push('}');
            groups.push(chunk);
        }
        writeln!(
            s,
            "loop{{let flow=match pc{{{dispatch}_=>return Err(Trap::Unreachable)}};match flow{{Flow::Break(step)=>return Ok(step),Flow::Continue(next)=>pc=next}}}}}}"
        )?;
    } else {
        writeln!(
            s,
            "loop{{match pc{{{code}_=>return Err(Trap::Unreachable)}}}}}}"
        )?;
    }
    Ok(Lowered {
        slots,
        function: s,
        shared_leaf: None,
        groups,
    })
}

type MemoryOperand = (String, bool, u64, Option<(usize, bool)>);
fn memory_operand(m: &Module, r: &mut BinaryReader<'_>) -> Res<MemoryOperand> {
    let flags = r.read_var_u32()?;
    if flags & 32 != 0 {
        let t = r.read_var_u32()? as usize;
        return Ok((
            String::new(),
            false,
            r.read_var_u64()?,
            Some((m.fields[t][0].bytes, m.shared_types[t])),
        ));
    }
    let index = if flags & 64 != 0 {
        r.read_var_u32()?
    } else {
        0
    };
    Ok((
        memory(index),
        m.memories[index as usize].shared,
        r.read_var_u64()?,
        None,
    ))
}

fn vector(m: &Module, out: &mut String, raw: &[u8], h: usize) -> Res<()> {
    let mut r = BinaryReader::new(raw, 0);
    let op = r.read_var_u32()?;
    let value = |i: usize| format!("combine(x[{i}],hi[{i}])");
    let (dst, expr) = match op {
        0..=11 | 84..=93 => {
            let (mem, shared, offset, array) = memory_operand(m, &mut r)?;
            let pair = op == 11 || (84..=91).contains(&op);
            let lane = if (84..=91).contains(&op) {
                r.read_u8()?
            } else {
                0
            };
            let addr = if pair { h - 2 } else { h - 1 };
            let input = if pair { value(h - 1) } else { "0".into() };
            let args = format!("{op},x[{addr}],{offset},{lane},{input}");
            let expr = if let Some((width, heap)) = array {
                let write = op == 11 || (88..=91).contains(&op);
                format!(
                    "rt.entities({heap},|rt|rt.heap.array_bytes(x[{}],{width},x[{addr}],{offset},{write},|bytes|vector_memory(bytes,{op},0,0,{lane},{input})))?",
                    addr - 1
                )
            } else if shared {
                format!("{mem}.with_memory_mut(|bytes|vector_memory(bytes,{args}))?")
            } else {
                format!("vector_memory(&mut {mem}.memory,{args})?")
            };
            if op == 11 || (88..=91).contains(&op) {
                writeln!(out, "{expr};")?;
                return Ok(());
            }
            (addr - usize::from(array.is_some()), expr)
        }
        12 => (
            h,
            format!("{}u128", u128::from_le_bytes(r.read_bytes(16)?.try_into()?)),
        ),
        _ => {
            let imm = match op {
                13 => u128::from_le_bytes(r.read_bytes(16)?.try_into()?),
                21..=34 => r.read_u8()? as u128,
                _ => 0,
            };
            let arity = simd::arity(op).ok_or_else(|| format!("unsupported SIMD opcode {op}"))?;
            let dst = h.checked_sub(arity).ok_or("invalid vector operand count")?;
            let arg = |n| {
                if n < arity {
                    value(dst + n)
                } else {
                    "0".into()
                }
            };
            // Keep common register operations visible to LLVM even across
            // generated crate boundaries. Do not inline the entire evaluator.
            let expr = match op {
                0x4d => format!("!{}", arg(0)),
                0x4e => format!("{}&{}", arg(0), arg(1)),
                0x4f => format!("{}&!{}", arg(0), arg(1)),
                0x50 => format!("{}|{}", arg(0), arg(1)),
                0x51 => format!("{}^{}", arg(0), arg(1)),
                0x52 | 0x109..=0x10c => format!("({}&{})|({}&!{})", arg(0), arg(2), arg(1), arg(2)),
                0x41..=0x4c
                | 0x5e..=0x5f
                | 0x67..=0x6a
                | 0x74
                | 0x75
                | 0x7a
                | 0x94
                | 0xe0..=0xff
                | 0x101..=0x104
                | 0x10d..=0x110 => {
                    format!("simd::float_lanes::<{op}>({},{})?", arg(0), arg(1))
                }
                0x53 => format!("({}!=0) as u128", arg(0)),
                _ if simd::specialized_unary(op) => {
                    format!("simd::unary_integer::<{op}>({})?", arg(0))
                }
                _ if simd::specialized(op) => {
                    format!("simd::binary_integer::<{op}>({},{})?", arg(0), arg(1))
                }
                _ => format!("simd::eval({op},{},{},{},{imm})?", arg(0), arg(1), arg(2)),
            };
            (dst, expr)
        }
    };
    writeln!(
        out,
        "{{let v={expr};x[{dst}]=v as u64;hi[{dst}]=(v>>64) as u64;}}"
    )?;
    Ok(())
}

fn atomic_memarg(r: &mut BinaryReader<'_>) -> Res<(u32, u64)> {
    let flags = r.read_var_u32()?;
    let index = if flags & 64 != 0 {
        r.read_var_u32()?
    } else {
        0
    };
    if flags & 16 != 0 {
        r.read_u8()?;
    }
    Ok((index, r.read_var_u64()?))
}

// The validator has already checked each natural alignment, operand type
// and memory index. Preserve the original offset width for memory64.
fn atomic(m: &Module, out: &mut String, raw: &[u8], h: usize) -> Res<()> {
    let mut r = BinaryReader::new(raw, 0);
    let op = r.read_var_u32()?;
    if op >= 0x4f {
        return entities::atomic(m, out, &mut r, op, h);
    }
    if op == 3 {
        writeln!(
            out,
            "std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);"
        )?;
        return Ok(());
    }
    let arity = match op {
        0 | 0x17..=0x47 => 2,
        1 | 2 | 0x48..=0x4e => 3,
        0x10..=0x16 => 1,
        _ => return Err(format!("unsupported atomic subopcode {op}").into()),
    };
    let (index, offset) = atomic_memarg(&mut r)?;
    let mem = memory(index);
    let addr = h.checked_sub(arity).ok_or("invalid atomic operands")?;
    let x = if arity >= 2 {
        format!("x[{}]", addr + 1)
    } else {
        "0".into()
    };
    let y = if arity >= 3 {
        format!("x[{}]", addr + 2)
    } else {
        "0".into()
    };
    match op {
        0 => writeln!(
            out,
            "x[{addr}]={mem}.atomic_notify(x[{addr}],{offset},{x})?;"
        )?,
        1 | 2 => writeln!(
            out,
            "x[{addr}]=rt.atomic_wait({index},{},x[{addr}],{offset},{x},{y})?;",
            op * 4
        )?,
        0x17..=0x1d => writeln!(out, "{mem}.atomic({op},x[{addr}],{offset},{x},{y})?;")?,
        _ => writeln!(
            out,
            "x[{addr}]={mem}.atomic({op},x[{addr}],{offset},{x},{y})?;"
        )?,
    }
    Ok(())
}

#[derive(Default)]
struct Legacy {
    handle: usize,
    catches: Vec<(usize, Option<u32>)>,
    skip: Option<(usize, usize)>,
}
impl Legacy {
    fn handler(&self, m: &Module, start: usize, base: usize) -> Res<String> {
        let mut text = String::new();
        // pc points just beyond the throwing instruction. Catch bodies are
        // outside the protected interval, including the other arms.
        if let Some((end, skip)) = self.skip {
            write!(text, "if pc>{start} && pc<={end}{{pc={skip};}}")?;
        }
        if let Some(&(end, _)) = self.catches.first() {
            write!(text, "if pc>{start} && pc<={end}{{")?;
            for &(at, tag) in &self.catches {
                if let Some(t) = tag {
                    let count = m.types[m.tags[t as usize] as usize].params().len();
                    write!(text, "if rt.same_tag(ex.tag,{}){{", m.tag_ids[t as usize])?;
                    if count != 0 {
                        let to = base + count;
                        write!(
                            text,
                            "if ex.low.len()!={count}{{return Err(Trap::InvalidException)}}x[{base}..{to}].copy_from_slice(&ex.low);if WIDE{{hi[{base}..{to}].copy_from_slice(&ex.high);}}"
                        )?;
                    }
                } else {
                    text.push('{');
                }
                write!(
                    text,
                    "x[{}]=handle;pc={};break 'caught;}}",
                    self.handle,
                    at + 1
                )?;
            }
            text.push('}');
        }
        Ok(text)
    }
}
