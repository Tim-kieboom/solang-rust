//! Which of the names that are there was meant by one that is not.

/// The name of `candidates` closest to `name`, when it is close enough to be a slip: one change for a short
/// name, one for every three characters of a longer one. A change adds, removes or replaces a character, or
/// swaps two that are beside each other. Of equally close ones the first in the alphabet is given.
pub fn closest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let limit = (name.chars().count() / 3).max(1);
    candidates
        .into_iter()
        // a name of one or two characters is close to every other such name
        .filter(|candidate| !candidate.eq_ignore_ascii_case(name) && name.chars().count() > 2)
        .map(|candidate| (changes(name, candidate), candidate))
        .filter(|&(changes, _)| changes <= limit)
        .min()
        .map(|(_, candidate)| candidate)
}

/// The number of changes from `left` to `right`.
fn changes(left: &str, right: &str) -> usize {
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    let mut before_last: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=right.len()).collect();
    for (i, &from) in left.iter().enumerate() {
        let mut row = vec![i + 1];
        for (j, &to) in right.iter().enumerate() {
            let replaced = last[j] + usize::from(from != to);
            let mut best = replaced.min(last[j + 1] + 1).min(row[j] + 1);
            if i > 0 && j > 0 && from == right[j - 1] && left[i - 1] == to {
                best = best.min(before_last[j - 1] + 1);
            }
            row.push(best);
        }
        before_last = std::mem::replace(&mut last, row);
    }
    last[right.len()]
}
