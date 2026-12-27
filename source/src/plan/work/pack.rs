use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

struct Group {
    ranks: Vec<usize>,
    cost: u64,
}

fn roster(groups: &[Vec<usize>], workers: usize) -> Option<usize> {
    if !(1..=32).contains(&workers) || groups.is_empty() {
        return None;
    }
    let mut seen = BTreeSet::new();
    for group in groups {
        if group.is_empty() || group.iter().any(|&rank| !seen.insert(rank)) {
            return None;
        }
    }
    Some(seen.len())
}

fn fits(sizes: &[usize], lanes: usize, limit: usize) -> bool {
    let mut free = vec![limit; lanes];
    if sizes.iter().all(|&size| {
        let Some(slot) = free.iter_mut().find(|slot| **slot >= size) else {
            return false;
        };
        *slot -= size;
        true
    }) {
        return true;
    }
    let mut states = BTreeSet::from([vec![limit; lanes]]);
    for &size in sizes {
        let mut next = BTreeSet::new();
        for state in states {
            for (i, &room) in state.iter().enumerate() {
                if room < size || (i > 0 && room == state[i - 1]) {
                    continue;
                }
                let mut after = state.clone();
                after[i] -= size;
                after.sort_unstable();
                next.insert(after);
            }
        }
        if next.is_empty() {
            return false;
        }
        states = next;
    }
    true
}

pub(super) fn frontier(groups: &[Vec<usize>], workers: usize) -> Option<Vec<crate::Value>> {
    let items = roster(groups, workers)?;
    let usable = workers.min(groups.len());
    let mut sizes: Vec<_> = groups.iter().map(Vec::len).collect();
    sizes.sort_unstable_by_key(|&size| Reverse(size));
    let largest = sizes[0];
    let bound = largest.max(items.div_ceil(usable));
    let possible = bound <= items / 3 && fits(&sizes, usable, items / 3);
    Some(vec![crate::json!({
        "workers":workers,"usable":usable,"unfillable":workers-usable,
        "groups":groups.len(),"largest":largest,"items":items,
        "lower_bound":bound,"ideal_3x_possible":possible,
        "unit_cost":true,"measured":false,"dispatch":false
    })])
}

fn assign(groups: &mut [Group], workers: usize, measured: bool) -> Option<(u64, Vec<Vec<usize>>)> {
    let load = |cost: u64, size: usize| if measured { cost } else { size as u64 };
    groups.sort_unstable_by_key(|g| (Reverse(load(g.cost, g.ranks.len())), g.ranks[0]));
    let mut lanes = vec![Vec::new(); workers];
    let mut costs = vec![0u64; workers];
    for group in groups {
        let i = (0..workers).min_by_key(|&i| load(costs[i], lanes[i].len()))?;
        costs[i] = costs[i].checked_add(group.cost)?;
        lanes[i].extend_from_slice(&group.ranks);
    }
    Some((costs.into_iter().max()?, lanes))
}

pub(super) fn pack(
    groups: Vec<Vec<usize>>,
    workers: usize,
    weights: &BTreeMap<usize, u64>,
) -> Option<Vec<Vec<usize>>> {
    let items = roster(&groups, workers)?;
    let measured = !weights.is_empty();
    if measured && weights.len() != items {
        return None;
    }
    let mut jobs = Vec::with_capacity(groups.len());
    let mut total = 0u64;
    let mut largest = 0;
    for ranks in groups {
        let mut cost = 0u64;
        for &rank in &ranks {
            let weight = if measured { *weights.get(&rank)? } else { 1 };
            if weight == 0 {
                return None;
            }
            cost = cost.checked_add(weight)?;
        }
        total = total.checked_add(cost)?;
        largest = largest.max(cost);
        jobs.push(Group { ranks, cost });
    }
    let (peak, mut lanes) = assign(&mut jobs, workers, false)?;
    let lower_bound = largest.max(total.div_ceil(workers as u64));
    if measured && peak > lower_bound {
        let (candidate, alternative) = assign(&mut jobs, workers, true)?;
        if candidate < peak {
            lanes = alternative;
        }
    }
    for lane in &mut lanes {
        lane.sort_unstable();
    }
    Some(lanes)
}

#[cfg(test)]
mod tests {
    use super::*;

    type Costs = BTreeMap<usize, u64>;

    fn load(ranks: &[usize], costs: &Costs) -> u64 {
        ranks
            .iter()
            .map(|r| costs.get(r).copied().unwrap_or(1))
            .sum()
    }

    fn reference(mut groups: Vec<Vec<usize>>, workers: usize, costs: &Costs) -> Vec<Vec<usize>> {
        groups.sort_by_key(|g| (Reverse(load(g, costs)), g[0]));
        let mut lanes: Vec<Vec<usize>> = vec![Vec::new(); workers];
        for group in groups {
            let lane = lanes
                .iter_mut()
                .min_by_key(|lane| load(lane, costs))
                .unwrap();
            lane.extend(group);
        }
        for lane in &mut lanes {
            lane.sort_unstable();
        }
        lanes
    }

    fn peak(lanes: &[Vec<usize>], costs: &Costs) -> u64 {
        lanes.iter().map(|lane| load(lane, costs)).max().unwrap()
    }

    fn check(groups: &[Vec<usize>], ranks: &[usize]) {
        let empty = Costs::new();
        let mut reversed = groups.to_vec();
        reversed.reverse();
        for workers in 1..=32 {
            let old = reference(groups.to_vec(), workers, &empty);
            assert_eq!(pack(reversed.clone(), workers, &empty).unwrap(), old);
            if workers > ranks.len() {
                continue;
            }
            for mask in 0..1usize << ranks.len() {
                let costs: Costs = ranks
                    .iter()
                    .enumerate()
                    .map(|(i, &r)| (r, if mask & (1 << i) == 0 { 1 } else { 9 }))
                    .collect();
                let lpt = reference(groups.to_vec(), workers, &costs);
                let want = if peak(&lpt, &costs) < peak(&old, &costs) {
                    &lpt
                } else {
                    &old
                };
                let lanes = pack(reversed.clone(), workers, &costs).unwrap();
                assert_eq!(&lanes, want);
                let mut all = lanes.concat();
                all.sort_unstable();
                assert_eq!(all, ranks);
                for group in groups {
                    assert!(
                        lanes
                            .iter()
                            .any(|lane| group.iter().all(|r| lane.contains(r)))
                    );
                }
            }
        }
    }

    fn partitions(groups: &mut Vec<Vec<usize>>, ranks: &[usize], next: usize) -> usize {
        if next == ranks.len() {
            check(groups, ranks);
            return 1;
        }
        let mut count = 0;
        for i in 0..groups.len() {
            groups[i].push(ranks[next]);
            count += partitions(groups, ranks, next + 1);
            groups[i].pop();
        }
        groups.push(vec![ranks[next]]);
        count += partitions(groups, ranks, next + 1);
        groups.pop();
        count
    }

    #[test]
    fn all_partitions_of_five_sparse_ranks_match_both_policies() {
        assert_eq!(partitions(&mut Vec::new(), &[0, 2, 7, 31, 541], 0), 52);
    }

    #[test]
    fn skew_improves_but_equal_and_worse_candidates_keep_the_roster() {
        let solve = |raw: &[u64]| {
            let weights = raw.iter().copied().enumerate().collect();
            let groups = (0..raw.len()).map(|rank| vec![rank]).collect();
            pack(groups, 2, &weights).unwrap()
        };
        assert_eq!(solve(&[6, 1, 6, 1]), [vec![0, 1], vec![2, 3]]);
        assert_eq!(solve(&[1, 2, 1]), [vec![0, 2], vec![1]]);
        assert_eq!(solve(&[6, 7, 5, 7, 5]), [vec![0, 2, 4], vec![1, 3]]);
    }

    #[test]
    fn unit_cost_ceiling_respects_indivisible_groups() {
        let report = |sizes: &[usize], workers| {
            let mut ranks = 0usize..;
            let groups: Vec<Vec<usize>> = sizes
                .iter()
                .map(|&n| ranks.by_ref().take(n).collect())
                .collect();
            frontier(&groups, workers).unwrap().remove(0)
        };
        assert_eq!(
            report(&[30, 40, 40], 5),
            crate::json!({
                "workers":5,"usable":3,"unfillable":2,"groups":3,"largest":40,
                "items":110,"lower_bound":40,"ideal_3x_possible":false,
                "unit_cost":true,"measured":false,"dispatch":false
            })
        );
        let blocked = report(&[3, 3, 3, 3], 3);
        assert_eq!(blocked["lower_bound"], 4);
        assert_eq!(blocked["ideal_3x_possible"], false);
        assert_eq!(report(&[3, 3, 3, 3], 4)["ideal_3x_possible"], true);
        assert_eq!(
            report(&[5, 5, 4, 4, 3, 3, 3, 3], 3)["ideal_3x_possible"],
            true
        );
    }

    #[test]
    fn reject_invalid_rosters_and_weight_domains() {
        let empty = Costs::new();
        for workers in [0, 33, usize::MAX] {
            assert!(frontier(&[vec![0]], workers).is_none());
            assert!(pack(vec![vec![0]], workers, &empty).is_none());
        }
        for groups in [
            vec![],
            vec![vec![]],
            vec![vec![0], vec![]],
            vec![vec![0, 0]],
            vec![vec![1, 2], vec![0, 2]],
        ] {
            assert!(frontier(&groups, 2).is_none());
            assert!(pack(groups, 2, &empty).is_none());
        }
        for costs in [
            Costs::from([(0, 1)]),
            Costs::from([(0, 1), (2, 1)]),
            Costs::from([(0, 1), (1, 1), (2, 1)]),
            Costs::from([(0, 0), (1, 1)]),
            Costs::from([(0, u64::MAX), (1, 1)]),
        ] {
            assert!(pack(vec![vec![0, 1]], 2, &costs).is_none());
            assert!(pack(vec![vec![0], vec![1]], 2, &costs).is_none());
        }
        let limit = Costs::from([(0, u64::MAX - 1), (1, 1)]);
        assert_eq!(
            pack(vec![vec![0, 1]], 2, &limit).unwrap(),
            [vec![0, 1], vec![]]
        );
    }
}
