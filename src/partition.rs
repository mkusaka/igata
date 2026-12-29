//! Deterministic source-file placement for generated packages.
use std::collections::BTreeSet;

/// Follow the profile only when both classes have live files. Split the
/// package budget in proportion to bytes without allocating empty crates.
/// Return the first cold package index, or the total for uniform profiles.
pub(super) fn groups(
    sizes: &[usize],
    limit: usize,
    hot: &BTreeSet<usize>,
) -> (Vec<Vec<usize>>, usize) {
    let limit = limit.min(sizes.len());
    if limit < 2 || hot.is_empty() || hot.len() == sizes.len() {
        return (
            balance_groups(sizes, limit, (0..sizes.len()).collect()),
            limit,
        );
    }
    let (hot_files, cold_files): (Vec<_>, Vec<_>) = (0..sizes.len()).partition(|i| hot.contains(i));
    let total = sizes.iter().map(|&n| n as u128).sum::<u128>();
    let hot_bytes = hot_files.iter().map(|&i| sizes[i] as u128).sum::<u128>();
    let share = ((hot_bytes * limit as u128 + total / 2) / total) as usize;
    let n = share.clamp(
        limit.saturating_sub(cold_files.len()).max(1),
        hot_files.len().min(limit - 1),
    );
    let mut groups = balance_groups(sizes, n, hot_files);
    groups.extend(balance_groups(sizes, limit - n, cold_files));
    (groups, n)
}

// Longest processing time first, using source length as a cost estimate.
// Stable input indices break ties so worker completion order never matters.
fn balance_groups(sizes: &[usize], limit: usize, mut files: Vec<usize>) -> Vec<Vec<usize>> {
    use std::cmp::Reverse;
    let mut groups = vec![Vec::new(); limit.min(files.len())];
    let mut loads = (0..groups.len())
        .map(|i| Reverse((0usize, i)))
        .collect::<std::collections::BinaryHeap<_>>();
    files.sort_unstable_by_key(|&i| (Reverse(sizes[i]), i));
    for i in files {
        let Reverse((load, group)) = loads.pop().unwrap();
        groups[group].push(i);
        loads.push(Reverse((load + sizes[i], group)));
    }
    groups
}

#[test]
fn classes_do_not_mix_or_create_empty_packages() {
    for count in 1..24 {
        let sizes = (0..count)
            .map(|i| if i == 0 { 1_000_000 } else { 1 + i % 5 })
            .collect::<Vec<_>>();
        for limit in 2..=8 {
            for first in 0..=count {
                let hot = BTreeSet::from_iter(0..first);
                let (groups, cold) = groups(&sizes, limit, &hot);
                assert_eq!(groups.len(), count.min(limit));
                assert!(groups.iter().all(|g| !g.is_empty()));
                let mut all = groups.iter().flatten().copied().collect::<Vec<_>>();
                all.sort_unstable();
                assert_eq!(all, (0..count).collect::<Vec<_>>());
                if first > 0 && first < count {
                    for (id, files) in groups.iter().enumerate() {
                        assert!(files.iter().all(|file| hot.contains(file) == (id < cold)));
                    }
                } else {
                    assert_eq!(cold, groups.len());
                }
            }
        }
    }
}

/// Bound the amount of live translation state both by function count and
/// by encoded size. A single oversized function is processed on its own.
pub(super) fn lower_batch<'a>(
    iter: &mut std::vec::IntoIter<crate::Body<'a>>,
    jobs: usize,
    lower: impl Fn(crate::Body<'a>) -> crate::Res<crate::lower::Lowered> + Sync,
) -> crate::Res<Vec<crate::lower::Lowered>> {
    let budget = jobs.min(8) * 256 * 1024;
    let mut bytes = 0;
    let mut sizes = Vec::new();
    for (_, body) in iter.as_slice().iter().take(jobs * 32) {
        let len = body.as_bytes().len();
        if !sizes.is_empty() && bytes + len > budget {
            break;
        }
        bytes += len;
        sizes.push(len);
    }
    let workers = jobs.min(bytes.div_ceil(4096)).min(sizes.len());
    if workers < 2 {
        return iter.by_ref().take(sizes.len()).map(lower).collect();
    }
    // Schedule by encoded size, then restore input order for both source
    // concatenation and validation diagnostics.
    let groups = balance_groups(&sizes, workers, (0..sizes.len()).collect());
    let mut batch = iter
        .by_ref()
        .take(sizes.len())
        .map(Some)
        .collect::<Vec<_>>();
    let mut results = std::thread::scope(|scope| {
        let mut tasks = Vec::with_capacity(workers);
        let emit = &lower;
        for group in groups {
            let work = group
                .into_iter()
                .map(|i| (i, batch[i].take().unwrap()))
                .collect::<Vec<_>>();
            tasks.push(scope.spawn(move || {
                work.into_iter()
                    .map(|(i, b)| (i, emit(b)))
                    .collect::<Vec<_>>()
            }));
        }
        tasks
            .into_iter()
            .flat_map(|t| t.join().unwrap())
            .collect::<Vec<_>>()
    });
    results.sort_unstable_by_key(|&(i, _)| i);
    results.into_iter().map(|(_, result)| result).collect()
}
