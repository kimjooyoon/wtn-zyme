use super::groups;
use crate::{Graph, plan::catalog};

fn graph(edges: &[(usize, &str, &str)]) -> Graph {
    let mut g = Graph::default();
    let order = &catalog().order;
    for &(rank, relation, file) in edges {
        let path = match relation {
            "fixture" => format!("wtn-zyme/source/src/plan/fixtures/{file}"),
            "checked_by" | "test" => format!("wtn-zyme/tests/{file}"),
            _ => panic!("unexpected relation"),
        };
        g.data.link(&order[rank], relation, &path);
        g.data.files.insert(path);
    }
    g
}

fn check(g: &Graph, ranks: &[usize], expected: &[Vec<usize>]) {
    let mut actual = groups(g, ranks);
    for group in &mut actual {
        group.sort_unstable();
    }
    actual.sort_unstable();
    assert_eq!(actual.as_slice(), expected);
}

#[test]
fn family_stays_together_with_disjoint_paths() {
    let g = graph(&[
        (0, "fixture", "first/a.rs"),
        (1, "fixture", "second/b.rs"),
        (0, "checked_by", "first.rs"),
        (1, "checked_by", "second.rs"),
    ]);
    check(&g, &[0, 1, 10], &[vec![0, 1], vec![10]]);
}

#[test]
fn six_independent_leaves_in_three_folders() {
    let g = graph(&[
        (0, "fixture", "alpha/one.rs"),
        (10, "fixture", "alpha/two.rs"),
        (20, "fixture", "beta/one.rs"),
        (30, "fixture", "beta/two.rs"),
        (40, "fixture", "gamma/one.rs"),
        (50, "fixture", "gamma/two.rs"),
        (0, "checked_by", "left/a.rs"),
        (10, "checked_by", "left/b.rs"),
        (20, "checked_by", "middle/a.rs"),
        (30, "checked_by", "middle/b.rs"),
        (40, "checked_by", "right/a.rs"),
        (50, "checked_by", "right/b.rs"),
    ]);
    check(
        &g,
        &[0, 10, 20, 30, 40, 50],
        &[vec![0], vec![10], vec![20], vec![30], vec![40], vec![50]],
    );
}

#[test]
fn exact_fixture_and_test_paths_form_distinct_groups() {
    let g = graph(&[
        (0, "fixture", "cases/a.rs"),
        (10, "fixture", "cases/a.rs"),
        (20, "fixture", "cases/b.rs"),
        (30, "fixture", "cases/c.rs"),
        (20, "checked_by", "suite/joint.rs"),
        (30, "checked_by", "suite/joint.rs"),
        (40, "test", "suite/joint.rs"),
        (50, "test", "other/joint.rs"),
    ]);
    check(
        &g,
        &[0, 10, 20, 30, 40, 50],
        &[vec![0, 10], vec![20, 30, 40], vec![50]],
    );
}

#[test]
fn only_a_selected_parent_joins_its_children() {
    let g = graph(&[
        (0, "fixture", "cases/a.rs"),
        (10, "fixture", "cases/b.rs"),
        (20, "fixture", "cases.rs"),
        (30, "fixture", "cases_extra/a.rs"),
    ]);
    check(&g, &[0, 10, 30], &[vec![0], vec![10], vec![30]]);
    check(&g, &[0, 10, 20, 30], &[vec![0, 10, 20], vec![30]]);
}

#[test]
fn nested_parent_before_child_does_not_own_its_sibling() {
    let g = graph(&[
        (0, "fixture", "cases/a.rs"),
        (10, "fixture", "cases/a/child.rs"),
        (20, "fixture", "cases/b/child.rs"),
        (30, "fixture", "cases/b.rs"),
    ]);
    check(&g, &[0, 10, 20, 30], &[vec![0, 10], vec![20, 30]]);
}

#[test]
fn later_test_owner_connects_family_and_fixture_transitively() {
    let g = graph(&[
        (1, "fixture", "suite/shared.rs"),
        (10, "fixture", "suite/shared.rs"),
        (10, "checked_by", "merge.rs"),
        (20, "checked_by", "joint.rs"),
        (30, "test", "joint.rs"),
        (30, "checked_by", "merge.rs"),
        (40, "fixture", "suite/independent.rs"),
    ]);
    check(
        &g,
        &[0, 1, 10, 20, 40],
        &[vec![0, 1, 10], vec![20], vec![40]],
    );
    check(
        &g,
        &[0, 1, 10, 20, 30, 40],
        &[vec![0, 1, 10, 20, 30], vec![40]],
    );
}
