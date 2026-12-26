//! `explain <name>`: what a fault means, with a wrong and a right example.

use std::process::ExitCode;

use compiler::Explanation;
use utils::similar::closest;

pub(crate) fn run(name: Option<String>) -> ExitCode {
    let Some(name) = name else {
        eprintln!("usage: explain <fault name>, for example `explain UseAfterMove`");
        return ExitCode::FAILURE;
    };
    let Some(explanation) = compiler::explain(&name) else {
        eprintln!("no fault is called `{name}`{}", meant(&name));
        return ExitCode::FAILURE;
    };

    print!("{}", text(explanation));
    ExitCode::SUCCESS
}

fn meant(name: &str) -> String {
    let names: Vec<_> = compiler::explanations()
        .map(|explanation| explanation.name)
        .collect();
    let same = names.iter().find(|other| other.eq_ignore_ascii_case(name));
    same.copied()
        .or_else(|| closest(name, names.iter().copied()))
        .map_or_else(String::new, |other| format!(": did you mean `{other}`?"))
}

fn text(explanation: Explanation) -> String {
    let Explanation {
        name,
        meaning,
        err,
        ok,
    } = explanation;

    let mut text = format!("{name}\n\n{meaning}\n");
    for (title, example) in [("Wrong", err), ("Right", ok)] {
        let Some(example) = example else {
            continue;
        };
        text.push_str(&format!("\n{title}:\n\n"));
        for line in example.lines() {
            text.push_str(&format!("    {line}\n"));
        }
    }
    text
}
