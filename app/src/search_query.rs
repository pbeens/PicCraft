//! Power-user search syntax: `field:text` terms typed in the normal search box.
//!
//! This only ADDS to the regular search. A query with no recognised `field:` prefix behaves exactly
//! as before (matched against the fields ticked in the search options). Once a query contains a
//! prefixed term, it is split into words and every word must match (AND):
//!
//! - `file:` file name, `folder:` folder name, `path:` full folder path
//! - `tag:` tags and keywords (and people), `people:` people names
//! - `caption:` caption text, `alt:` accessibility text, `type:` file type or extension,
//!   `date:` taken or modified date
//! - `has:alt` and `missing:alt` filter by whether accessibility text is present
//!
//! Wrap a value in double quotes to include spaces (`caption:"golden gate"`). Plain words with no
//! prefix are searched in the fields ticked in the search options, like a normal search.

/// A field a power-user term can be limited to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchField {
    File,
    Folder,
    Path,
    Tag,
    People,
    Caption,
    Alt,
    Has,
    Missing,
    Type,
    Date,
}

impl SearchField {
    fn from_prefix(prefix: &str) -> Option<Self> {
        Some(match prefix {
            "file" | "filename" => SearchField::File,
            "folder" => SearchField::Folder,
            "path" => SearchField::Path,
            "tag" | "tags" => SearchField::Tag,
            "people" | "person" => SearchField::People,
            "caption" => SearchField::Caption,
            "alt" => SearchField::Alt,
            "has" => SearchField::Has,
            "missing" => SearchField::Missing,
            "type" => SearchField::Type,
            "date" => SearchField::Date,
            _ => return None,
        })
    }
}

/// One word of a power-user query; `field` is `None` for a plain word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryTerm {
    pub field: Option<SearchField>,
    /// Lower-cased text to look for.
    pub text: String,
}

/// Splits on spaces, keeping text inside double quotes together (the quotes are dropped).
fn split_words(raw: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in raw.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words
}

/// A saved rule in short pieces to show one by one, such as `Tag: family`, as typed. A rule with no
/// recognised `field:` is matched as a whole, so it is one piece.
pub fn describe(raw: &str) -> Vec<String> {
    let raw = raw.trim();
    let quoted = |text: &str| format!("\u{201C}{text}\u{201D}");
    let mut any = false;
    let pieces = split_words(raw).into_iter().filter_map(|word| {
        if let Some((prefix, value)) = word.split_once(':') {
            let prefix = prefix.to_ascii_lowercase();
            if let Some(field) = SearchField::from_prefix(&prefix) {
                any = true;
                let value = value.trim();
                return (!value.is_empty()).then(|| format!("{field:?}: {value}"));
            }
        }
        Some(quoted(&word))
    }).collect();
    if any { pieces } else if raw.is_empty() { Vec::new() } else { vec![quoted(raw)] }
}

/// Parses an already trimmed, lower-cased query. Returns `None` when the query is an ordinary
/// search (no recognised `field:` prefix with text after it, or just a single `tag:` term, which
/// keeps its existing behaviour), so callers fall back to the normal matching.
pub fn parse_power_query(raw_lower: &str) -> Option<Vec<QueryTerm>> {
    if !raw_lower.contains(':') {
        return None;
    }
    let mut terms: Vec<QueryTerm> = Vec::new();
    for word in split_words(raw_lower) {
        if let Some((prefix, value)) = word.split_once(':') {
            if let Some(field) = SearchField::from_prefix(prefix) {
                let value = value.trim();
                // `tag:` with nothing after it yet (still typing) must not blank the grid.
                if !value.is_empty() {
                    terms.push(QueryTerm {
                        field: Some(field),
                        text: value.to_string(),
                    });
                }
                continue;
            }
        }
        terms.push(QueryTerm {
            field: None,
            text: word,
        });
    }
    if !terms.iter().any(|t| t.field.is_some()) {
        return None;
    }
    if terms.len() == 1 && terms[0].field == Some(SearchField::Tag) {
        return None;
    }
    Some(terms)
}

/// True when every term matches. `matches(field, text)` answers one term for one photo.
pub fn all_terms_match(
    terms: &[QueryTerm],
    mut matches: impl FnMut(Option<SearchField>, &str) -> bool,
) -> bool {
    terms.iter().all(|t| matches(t.field, &t.text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(field: Option<SearchField>, text: &str) -> QueryTerm {
        QueryTerm { field, text: text.into() }
    }

    #[test]
    fn rules_are_described_in_pieces() {
        assert_eq!(describe(" tag:Family "), ["Tag: Family"]);
        assert_eq!(describe("tag:\"Golden Gate\" type:jpg fog"), ["Tag: Golden Gate", "Type: jpg", "\u{201C}fog\u{201D}"]);
        assert_eq!(describe("golden gate"), ["\u{201C}golden gate\u{201D}"]);
        assert!(describe("  ").is_empty());
    }

    #[test]
    fn plain_queries_are_not_power_queries() {
        assert_eq!(parse_power_query("golden gate"), None);
        assert_eq!(parse_power_query("12:30 sunset"), None, "an unknown prefix is just text");
        assert_eq!(parse_power_query("tag:europe"), None, "a lone tag: keeps its existing behaviour");
        assert_eq!(parse_power_query("tag:"), None);
        assert_eq!(parse_power_query(""), None);
    }

    #[test]
    fn prefixed_terms_split_into_fields_and_plain_words() {
        let q = parse_power_query("file:img_12 tag:trip sunset").unwrap();
        assert_eq!(
            q,
            vec![
                t(Some(SearchField::File), "img_12"),
                t(Some(SearchField::Tag), "trip"),
                t(None, "sunset"),
            ]
        );
    }

    #[test]
    fn quotes_keep_spaces_together_and_empty_values_are_ignored() {
        let q = parse_power_query("caption:\"golden gate\" type:jpg people:").unwrap();
        assert_eq!(
            q,
            vec![t(Some(SearchField::Caption), "golden gate"), t(Some(SearchField::Type), "jpg")]
        );
        let q = parse_power_query("\"golden gate\" folder:trip").unwrap();
        assert_eq!(q, vec![t(None, "golden gate"), t(Some(SearchField::Folder), "trip")]);
    }

    #[test]
    fn every_supported_prefix_and_alias_is_recognised() {
        for (word, field) in [
            ("file", SearchField::File),
            ("folder", SearchField::Folder),
            ("path", SearchField::Path),
            ("tag", SearchField::Tag),
            ("tags", SearchField::Tag),
            ("people", SearchField::People),
            ("person", SearchField::People),
            ("caption", SearchField::Caption),
            ("alt", SearchField::Alt),
            ("has", SearchField::Has),
            ("missing", SearchField::Missing),
            ("type", SearchField::Type),
            ("date", SearchField::Date),
        ] {
            let q = parse_power_query(&format!("{word}:x extra")).unwrap();
            assert_eq!(q[0].field, Some(field), "{word}");
        }
    }

    #[test]
    fn all_terms_must_match() {
        let q = parse_power_query("file:a tag:b").unwrap();
        assert!(all_terms_match(&q, |_, _| true));
        assert!(!all_terms_match(&q, |f, _| f == Some(SearchField::File)));
    }
}
