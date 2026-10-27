use super::projects;
use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use std::cmp::Reverse;

/// One match: the index of the entry and the positions of the matched characters in its title.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Hit {
    pub index: usize,
    pub marks: Vec<usize>,
}

/// Ranks `entries` (a title and more text to match) against `query`, as fzf does. Entries that contain every
/// word of the query come first, then the other fuzzy matches; each group is best score first. Equal entries
/// keep their order, and an empty query keeps every entry in order.
pub fn rank(query: &str, entries: &[(&str, String)]) -> Vec<Hit> {
    if query.trim().is_empty() {
        return (0..entries.len())
            .map(|index| Hit {
                index,
                marks: Vec::new(),
            })
            .collect();
    }
    let pattern = Pattern::new(
        query,
        CaseMatching::Ignore,
        Normalization::Smart,
        AtomKind::Fuzzy,
    );
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buffer = Vec::new();
    let mut ranked = Vec::new();
    for (index, (title, rest)) in entries.iter().enumerate() {
        let text = format!("{title} {rest}");
        let mut indices = Vec::new();
        let score = pattern.indices(
            Utf32Str::new(&text, &mut buffer),
            &mut matcher,
            &mut indices,
        );
        let words = projects::matches(query, &text);
        let Some(score) = score.or(words.then_some(0)) else {
            continue;
        };
        let length = title.chars().count() as u32;
        indices.sort_unstable();
        indices.dedup();
        let marks = indices
            .into_iter()
            .filter(|position| *position < length)
            .map(|position| position as usize)
            .collect();
        ranked.push((!words, Reverse(score), Hit { index, marks }));
    }
    ranked.sort_by_key(|(fuzzy, score, hit)| (*fuzzy, *score, hit.index));
    ranked.into_iter().map(|(_, _, hit)| hit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<(&'static str, String)> {
        vec![
            ("Refactor the status bar", "api main".into()),
            ("Review sidebar tests", "web".into()),
            ("Write notes", "notes".into()),
            ("Fix sidebar layout", "web feature/layout".into()),
        ]
    }

    fn order(query: &str) -> Vec<usize> {
        rank(query, &entries())
            .into_iter()
            .map(|hit| hit.index)
            .collect()
    }

    #[test]
    fn word_matches_come_before_fuzzy_matches_and_others_drop_out() {
        assert_eq!(order(""), [0, 1, 2, 3]);
        let mut sidebar = order("sidebar");
        sidebar.sort_unstable();
        assert_eq!(sidebar, [1, 3]);
        // "re st": 0 and 1 contain both words, 2 and 3 match only as fuzzy.
        let mut mixed = order("re st");
        assert_eq!(mixed.len(), 4);
        mixed[..2].sort_unstable();
        assert_eq!(&mixed[..2], [0, 1], "word matches first: {mixed:?}");
        assert!(order("zzz").is_empty());
        // The session and branch also match.
        assert_eq!(order("layout web"), [3]);
        assert_eq!(order("notes"), [2]);
    }

    #[test]
    fn marks_the_matched_title_characters() {
        let hits = rank("fix", &entries());
        assert_eq!(hits[0].index, 3);
        assert_eq!(hits[0].marks, [0, 1, 2]);
        // A match in the session name marks nothing in the title.
        let hits = rank("main", &entries());
        assert_eq!(hits[0].index, 0);
        assert!(hits[0].marks.is_empty());
    }
}
