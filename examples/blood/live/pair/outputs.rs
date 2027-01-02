#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Copy,
    Clock,
    Grid,
    Extract,
    Glue,
    Receipt,
    Prior,
    Cases,
    Program,
    Selector,
    History,
}

pub struct Product {
    pub dest: String,
    pub op: Op,
    pub sources: Vec<String>,
}

pub fn outputs(key: &str) -> Option<Vec<Product>> {
    use Op::*;
    if !matches!(key, "choice" | "approval") {
        return None;
    }
    let mut files = Vec::new();
    let mut emit = |dest: String, op, sources: &[&str]| {
        files.push(Product {
            dest,
            op,
            sources: sources.iter().map(|s| s.to_string()).collect(),
        })
    };
    let checks = ["src/checks.rs", "src/checks/choice.rs"];
    let order = "ecosystem/equivalence/order";
    let local = |leaf: &str| format!("{key}/{leaf}");
    emit(
        "ordered/wire.rs".into(),
        Copy,
        &["proof/induction/ordered/wire.rs"],
    );
    emit(local("checks/graph.json"), Copy, &["src/checks/graph.json"]);
    for leaf in ["packet.in", "template.in"] {
        emit(
            local(leaf),
            Copy,
            &[&format!("proof/induction/choice/{leaf}")],
        );
    }
    emit(
        local("clock.json"),
        Clock,
        &[&format!("{order}/received.cases.json")],
    );
    emit(local("extracted.rs"), Extract, &checks);
    emit(
        local("runner.rs"),
        Copy,
        &[&format!("proof/induction/{key}/runner.rs")],
    );
    if key == "choice" {
        emit(
            local("history.rs"),
            Copy,
            &["proof/induction/choice/history.rs"],
        );
        emit(
            local("confirmation.json"),
            Copy,
            &["src/checks/confirmation.json"],
        );
        let paths = ["purchase", "confirm", "span", "follow", "sequence"]
            .map(|k| format!("{order}/received.{k}.cases.json"));
        emit(
            local("input.json"),
            Grid,
            &paths.each_ref().map(String::as_str),
        );
    } else {
        for leaf in ["harness.rs", "fixture.in"] {
            emit(
                local(leaf),
                Copy,
                &[&format!("proof/induction/approval/{leaf}")],
            );
        }
        emit(
            local("purchase.rs"),
            Copy,
            &["src/checks/choice/purchase.rs"],
        );
        emit(local("opening.bin"), Copy, &["fixtures/buyer-open-25.bin"]);
        for leaf in ["span", "sequence", "sequence.cases", "purchase.cases"] {
            let file = format!("{order}/received.{leaf}.json");
            emit(file.clone(), Copy, &[&file]);
        }
        emit(
            local("prior.json"),
            Prior,
            &["src/checks/confirmation.json"],
        );
        emit(
            local("receipt.json"),
            Receipt,
            &["src/checks/confirmation.json"],
        );
        emit(
            local("choices.json"),
            Cases,
            &["proof/induction/choice/observed.json"],
        );
        emit(
            local("program.json"),
            Program,
            &["proof/induction/choice/scope.json"],
        );
        emit(local("glue.rs"), Glue, &checks);
        emit(
            local("selector.rs"),
            Selector,
            &["proof/induction/choice/runner.rs"],
        );
        emit(
            local("history.rs"),
            History,
            &["proof/induction/choice/history.rs"],
        );
    }
    Some(files)
}
