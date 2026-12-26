//! `sol explain <name>`: what a fault means, with a wrong and a right example. The text is in `explain.md`,
//! a section per name, and the tests compile every example of it.

/// What `sol explain` says about one fault name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Explanation {
    pub name: &'static str,
    pub meaning: &'static str,
    /// A source with this fault. `None` when no source text on its own has it.
    pub err: Option<&'static str>,
    /// The same written without the fault.
    pub ok: Option<&'static str>,
}

const TEXT: &str = include_str!("explain.md");

/// The explanation of the fault called `name`.
pub fn explain(name: &str) -> Option<Explanation> {
    explanations().find(|explanation| explanation.name == name)
}

/// Every explanation, in the order of the text.
pub fn explanations() -> impl Iterator<Item = Explanation> {
    TEXT.split("\n## ").skip(1).filter_map(section)
}

/// A section: its name on the first line, then the meaning, then the examples in their fences.
fn section(text: &'static str) -> Option<Explanation> {
    let (name, body) = text.split_once('\n')?;
    let meaning = body.split_once("```").map_or(body, |(meaning, _)| meaning);
    Some(Explanation {
        name: name.trim(),
        meaning: meaning.trim(),
        err: fenced(body, "```err\n"),
        ok: fenced(body, "```ok\n"),
    })
}

fn fenced(body: &'static str, fence: &str) -> Option<&'static str> {
    let (_, after) = body.split_once(fence)?;
    after.split_once("```").map(|(example, _)| example)
}
