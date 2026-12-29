//! What a headline has to be before it is said: whole clauses, as someone would
//! say them aloud. A sentence that is not is left out; its numbers stand on the
//! chart and in `--stats`.

/// The clauses of a sentence. One in brackets, as in the name of a bar, `Realty
/// (55 days late; disputed)`, is no clause of its own.
pub(super) fn clauses(sentence: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let (mut from, mut depth) = (0, 0usize);
    for (i, c) in sentence.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            ';' if depth == 0 && sentence[i..].starts_with("; ") => {
                found.push(&sentence[from..i]);
                from = i + 2;
            }
            _ => {}
        }
    }
    found.push(&sentence[from..]);
    // A bracket that a name never closes holds nothing together.
    if depth > 0 { sentence.split("; ").collect() } else { found }
}

/// Whether every bracket of a clause is closed: one that is not was cut.
pub(super) fn whole(clause: &str) -> bool {
    let count = |of: [char; 2]| clause.chars().filter(|c| of.contains(c)).count();
    count(['(', '[']) == count([')', ']'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_in_brackets_is_never_cut() {
        let said = "Pinecrest Realty (3,200 is 55 days late; disputed) is highest at $6,400; Oak is next at $900";
        assert_eq!(clauses(said), ["Pinecrest Realty (3,200 is 55 days late; disputed) is highest at $6,400", "Oak is next at $900"]);
        assert_eq!(clauses("a; b"), ["a", "b"]);
        assert_eq!(clauses("x (a; b"), ["x (a", "b"]);
        assert!(whole("x (a; b)") && !whole("x (a"));
    }
}
