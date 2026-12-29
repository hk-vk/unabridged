//! Whether two titles name the same book.

/// The words of a title, without edition notes like "(Unabridged)".
pub fn title_words(title: &str) -> Vec<String> {
    let mut plain = String::new();
    let mut depth = 0;
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    let plain = plain.split([':', '|']).next().unwrap_or_default();
    plain
        .split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|w| !w.is_empty() && !["unabridged", "abridged", "audiobook"].contains(&w.as_str()))
        .collect()
}

/// Whether a search result's title is this book's: the same words, allowing
/// for a subtitle on either side.
pub fn same_title(ours: &[String], theirs: &str) -> bool {
    let theirs = title_words(theirs);
    !ours.is_empty() && theirs.starts_with(ours)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_match_loosely() {
        let ours = title_words("High Output Management (Unabridged)");
        assert_eq!(ours, vec!["high", "output", "management"]);
        assert!(same_title(&ours, "High output management"));
        assert!(same_title(&ours, "High Output Management: A Guide"));
        assert!(!same_title(&ours, "High Output"));
        assert!(!same_title(&ours, "Management"));
    }
}
