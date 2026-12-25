#[macro_use]
mod support;

use taskgraph::TaskGraph;

#[test]
fn orders_by_dependencies_then_insertion() {
    let mut g = v!(TaskGraph::new());
    let fetch = v!(g.add_task("fetch"));
    let compile = v!(g.add_task("compile"));
    let lint = v!(g.add_task("lint"));
    let test = v!(g.add_task("test"));
    assert!(!failed!(g.add_dependency(compile.clone(), fetch.clone())));
    assert!(!failed!(g.add_dependency(test.clone(), compile.clone())));
    assert!(!failed!(g.add_dependency(lint.clone(), fetch.clone())));
    let order: Vec<&str> = g.execution_order().into_iter().map(|id| g.name(id)).collect();
    assert_eq!(order, vec!["fetch", "compile", "lint", "test"]);
}

#[test]
fn rejects_cycles_without_changing_the_graph() {
    let mut g = v!(TaskGraph::new());
    let a = v!(g.add_task("a"));
    let b = v!(g.add_task("b"));
    let c = v!(g.add_task("c"));
    assert!(!failed!(g.add_dependency(b.clone(), a.clone())));
    assert!(!failed!(g.add_dependency(c.clone(), b.clone())));
    assert!(failed!(g.add_dependency(a.clone(), c.clone())));
    assert!(failed!(g.add_dependency(a.clone(), a.clone())));
    let order: Vec<&str> = g.execution_order().into_iter().map(|id| g.name(id)).collect();
    assert_eq!(order, vec!["a", "b", "c"]);
}

#[test]
fn dependents_in_insertion_order() {
    let mut g = v!(TaskGraph::new());
    let base = v!(g.add_task("base"));
    let x = v!(g.add_task("x"));
    let y = v!(g.add_task("y"));
    let owned = String::from("z");
    let z = v!(g.add_task(&owned));
    assert!(!failed!(g.add_dependency(y.clone(), base.clone())));
    assert!(!failed!(g.add_dependency(x.clone(), base.clone())));
    assert!(!failed!(g.add_dependency(z.clone(), base.clone())));
    let names: Vec<&str> = g.dependents(base).into_iter().map(|id| g.name(id)).collect();
    assert_eq!(names, vec!["y", "x", "z"]);
}

#[test]
fn duplicate_names_allowed() {
    let mut g = v!(TaskGraph::new());
    let first = v!(g.add_task("same"));
    let second = v!(g.add_task("same"));
    assert!(first != second);
    assert_eq!(g.execution_order().len(), 2);
}
