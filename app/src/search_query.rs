//! Power-user search syntax: `field:text` terms typed in the normal search box.
//!
//! This only ADDS to the regular search. A query with no recognised `field:` prefix behaves exactly
//! as before (matched against the fields ticked in the search options). Once a query contains a
//! prefixed term, it is split into words and every word must match (AND):
//!
//! - `file:` file name, `folder:` folder name, `path:` full folder path
//! - `tag:` tags and keywords (and people), `people:` people names
//! - `caption:` caption text, `alt:` accessibility text, `type:` file type or extension (`raw` is every RAW),
//!   `date:` taken or modified date
//! - `has:alt` and `missing:alt` filter by whether accessibility text is present
//! - `rating:`, `flag:` and `is:virtual` go by stars, flag and virtual versions. `AlbumRule` takes
//!   these out first, because they change without the search index being made again
//!
//! Wrap a value in double quotes to include spaces (`caption:"golden gate"`). Plain words with no
//! prefix are searched in the fields ticked in the search options, like a normal search.

use crate::tags::{FlagFilter, MarksFilter, MAX_RATING};

/// A smart album's rule, or what is typed in the search box: stars, a flag and whether it is a
/// virtual version, and a search for the rest. A photo has to match it all.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlbumRule {
    pub marks: MarksFilter,
    /// Only virtual versions.
    pub only_versions: bool,
    /// What is left, in the syntax of the search box and as typed.
    pub search: String,
    /// A `rating:`, `flag:` or `is:` that can't be used. It is searched for as ordinary text.
    pub problem: Option<String>,
}

impl AlbumRule {
    /// Reads `rating:4` (or more), `rating:=4` (exactly), `rating:none`, `flag:picked`,
    /// `flag:rejected`, `flag:none`, `flag:not-rejected` and `is:virtual` out of a rule. A space
    /// after the colon is fine.
    pub fn parse(raw: &str) -> Self {
        Self::read(raw, false)
    }

    /// The same for the search box, where a `rating:` with nothing after it is still being typed
    /// and must not empty the grid.
    pub fn typed(raw: &str) -> Self {
        Self::read(raw, true)
    }

    fn read(raw: &str, typing: bool) -> Self {
        let (mut stars, mut flag, mut problem) = (None, None, None);
        let (mut only_versions, mut unfinished) = (false, false);
        let mut rest = Vec::new();
        let mut words = split_words(raw).into_iter().peekable();
        while let Some(mut word) = words.next() {
            let own = word.strip_suffix(':').map(str::to_ascii_lowercase);
            if let Some(own) = own.filter(|p| matches!(p.as_str(), "rating" | "flag" | "is")) {
                let fits = |next: &String| {
                    let next = next.to_ascii_lowercase();
                    match own.as_str() {
                        "rating" => read_stars(&next).is_some(),
                        "flag" => read_flag(&next).is_some(),
                        _ => is_version_word(&next),
                    }
                };
                if let Some(next) = words.next_if(fits) {
                    word.push_str(&next);
                } else if typing {
                    unfinished = true;
                    continue;
                }
            }
            let (prefix, value) = word.split_once(':').unwrap_or_default();
            let value = value.trim().to_ascii_lowercase();
            let (understood, repeated, help) = match prefix.to_ascii_lowercase().as_str() {
                "rating" => {
                    let found = read_stars(&value);
                    let again = found.is_some() && stars.is_some();
                    if !again { stars = stars.or(found); }
                    (found.is_some(), again, "After rating: use 1 to 5 for that many stars or more, =3 for exactly 3, or none.")
                }
                "flag" => {
                    let found = read_flag(&value);
                    let again = found.is_some() && flag.is_some();
                    if !again { flag = flag.or(found); }
                    (found.is_some(), again, "After flag: use picked, rejected, none or not-rejected.")
                }
                "is" => {
                    let found = is_version_word(&value);
                    only_versions |= found;
                    (found, false, "After is: use virtual, for virtual versions.")
                }
                _ => {
                    rest.push(word);
                    continue;
                }
            };
            if repeated {
                problem = Some(format!("Use {}: only once in a rule.", prefix.to_ascii_lowercase()));
            } else if !understood {
                problem = Some(help.to_string());
            }
            if repeated || !understood { rest.push(word); }
        }
        // A rule without them is left exactly as it is.
        let search = if stars.is_none() && flag.is_none() && !only_versions && !unfinished { raw.trim().to_string() } else { join_words(&rest) };
        let (min_rating, exactly) = stars.unwrap_or_default();
        Self { marks: MarksFilter { min_rating, exactly, flag: flag.unwrap_or_default() }, only_versions, search, problem }
    }

    /// Whether it asks for anything besides the search.
    pub fn narrows(&self) -> bool {
        self.marks.is_active() || self.only_versions
    }

    /// The rule in short pieces to show one by one.
    pub fn pieces(&self) -> Vec<String> {
        let mut pieces = describe(&self.search);
        let stars = MarksFilter { flag: FlagFilter::Any, ..self.marks };
        let flag = MarksFilter { flag: self.marks.flag, ..Default::default() };
        pieces.extend([stars, flag].iter().filter(|m| m.is_active()).map(MarksFilter::summary));
        if self.only_versions { pieces.push("Virtual versions".into()); }
        pieces
    }
}

/// What is typed in the search box in short pieces, in that order, each with the search that is left
/// without it. Words searched as one phrase are one piece. Something still being typed, such as a
/// `tag:` with nothing after it, stays in what is left and is no piece.
pub fn typed_pieces(raw: &str) -> Vec<(String, String)> {
    let words = split_raw(raw);
    // Each part is one word, or two for `is: virtual`. `None` is plain text.
    let mut parts: Vec<(Vec<&str>, Option<String>)> = Vec::new();
    let (mut stars, mut flag, mut fields) = (false, false, false);
    let mut i = 0;
    while i < words.len() {
        let pair = words.get(i + 1).filter(|_| words[i].ends_with(':')).map(|next| vec![words[i], *next]);
        let marks = |part: &[&str]| {
            let rule = AlbumRule::typed(&part.join(" "));
            (rule.narrows() && rule.search.is_empty()).then_some(rule)
        };
        let found = pair.and_then(|p| marks(&p).map(|rule| (p, rule))).or_else(|| marks(&words[i..=i]).map(|rule| (vec![words[i]], rule)));
        if let Some((part, rule)) = found {
            i += part.len();
            let (has_stars, has_flag) = (MarksFilter { flag: FlagFilter::Any, ..rule.marks }.is_active(), rule.marks.flag != FlagFilter::Any);
            // Only the first counts. Another is searched for as text.
            let again = (has_stars && stars) || (has_flag && flag);
            (stars, flag) = (stars || has_stars, flag || has_flag);
            parts.push((part, (!again).then(|| rule.pieces().concat())));
            continue;
        }
        let word = split_words(words[i]).concat();
        let prefix = word.split_once(':').map(|(prefix, _)| prefix.to_ascii_lowercase());
        let label = match prefix {
            Some(p) if SearchField::from_prefix(&p).is_some() => { fields = true; Some(describe(words[i]).concat()) }
            Some(p) if word.len() == p.len() + 1 && matches!(p.as_str(), "rating" | "flag" | "is") => Some(String::new()),
            _ => None,
        };
        parts.push((vec![words[i]], label));
        i += 1;
    }
    let left = |without: &dyn Fn(usize) -> bool| {
        parts.iter().enumerate().filter(|(i, _)| !without(*i)).flat_map(|(_, (words, _))| words.iter().copied()).collect::<Vec<_>>().join(" ")
    };
    let mut pieces = Vec::new();
    let mut phrase = false;
    for (i, (words, label)) in parts.iter().enumerate() {
        match label {
            Some(label) if label.is_empty() => {}
            Some(label) => pieces.push((label.clone(), left(&|other| other == i))),
            None if fields => pieces.push((format!("\u{201C}{}\u{201D}", split_words(&words.join(" ")).join(" ")), left(&|other| other == i))),
            None if phrase => {}
            None => {
                phrase = true;
                pieces.push((format!("\u{201C}{}\u{201D}", AlbumRule::typed(raw).search), left(&|other| parts[other].1.is_none())));
            }
        }
    }
    pieces
}

/// The fewest stars, and whether it has to be exactly that many.
fn read_stars(value: &str) -> Option<(u8, bool)> {
    if value == "none" { return Some((0, true)); }
    let (number, exactly) = match value.strip_prefix('=') {
        Some(number) => (number, true),
        None => (value.strip_suffix('+').unwrap_or(value), false),
    };
    number.parse().ok().filter(|n| *n <= MAX_RATING).map(|n| (n, exactly))
}

fn is_version_word(value: &str) -> bool {
    matches!(value, "virtual" | "version")
}

fn read_flag(value: &str) -> Option<FlagFilter> {
    Some(match value {
        "picked" | "pick" => FlagFilter::Picked,
        "rejected" | "reject" => FlagFilter::Rejected,
        "none" | "unflagged" => FlagFilter::Unflagged,
        "not-rejected" => FlagFilter::HideRejected,
        _ => return None,
    })
}

/// Puts words from `split_words` back together. Quotes only mean something among `field:` words.
fn join_words(words: &[String]) -> String {
    let fields = words.iter().any(|w| w.split_once(':').is_some_and(|(p, _)| SearchField::from_prefix(&p.to_ascii_lowercase()).is_some()));
    let quoted = |word: &String| if fields && word.contains(char::is_whitespace) { format!("\"{word}\"") } else { word.clone() };
    words.iter().map(quoted).collect::<Vec<_>>().join(" ")
}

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

/// The same words as `split_words`, as they were typed.
fn split_raw(raw: &str) -> Vec<&str> {
    let (mut words, mut start, mut in_quotes) = (Vec::new(), None, false);
    for (at, ch) in raw.char_indices() {
        if ch == '"' { in_quotes = !in_quotes; }
        if ch.is_whitespace() && !in_quotes {
            if let Some(from) = start.take() { words.push(&raw[from..at]); }
        } else if start.is_none() {
            start = Some(at);
        }
    }
    words.extend(start.map(|from| raw[from..].trim_end()));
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
    // One with a space in it was in quotes, which the ordinary search doesn't take off.
    if terms.len() == 1 && terms[0].field == Some(SearchField::Tag) && !terms[0].text.contains(char::is_whitespace) {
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
    fn album_rules_take_stars_and_flags_out_of_the_search() {
        let rule = |raw: &str| {
            let r = AlbumRule::parse(raw);
            assert_eq!(r.problem, None, "{raw}");
            (r.marks.min_rating, r.marks.exactly, r.marks.flag, r.search)
        };
        use FlagFilter::*;
        assert_eq!(rule("rating:4"), (4, false, Any, String::new()));
        assert_eq!(rule("Rating:4+ tag:\"Golden Gate\" FLAG:Picked fog"), (4, false, Picked, "\"tag:Golden Gate\" fog".into()));
        assert_eq!(describe("\"tag:Golden Gate\" fog"), describe("tag:\"Golden Gate\" fog"), "the same to the search");
        assert_eq!(rule("golden gate flag:not-rejected"), (0, false, HideRejected, "golden gate".into()));
        assert_eq!(rule("rating:=3 flag:rejected"), (3, true, Rejected, String::new()));
        assert_eq!(rule("rating:none flag:none"), (0, true, Unflagged, String::new()));
        // Without them, the rule is not touched.
        assert_eq!(rule(" tag:\"a  b\" "), (0, false, Any, "tag:\"a  b\"".into()));
        assert_eq!(AlbumRule::parse("flag:picked tag:Lake rating:5").pieces(), ["Tag: Lake", "5 stars", "Picked"]);
        for wrong in ["rating:7", "rating:", "flag:blue", "flag:picked flag:rejected", "rating:3 rating:4"] {
            assert!(AlbumRule::parse(wrong).problem.is_some(), "{wrong}");
        }
        assert_eq!(AlbumRule::parse("flag:blue").search, "flag:blue");
    }

    #[test]
    fn virtual_versions_can_be_asked_for_with_or_without_a_space() {
        for raw in ["is:virtual", "is: virtual", "IS:Virtual", "is:version"] {
            let rule = AlbumRule::parse(raw);
            assert!(rule.only_versions && rule.narrows() && rule.problem.is_none(), "{raw}");
            assert_eq!((rule.search.as_str(), rule.pieces()), ("", vec!["Virtual versions".to_string()]));
        }
        let rule = AlbumRule::typed("is:virtual tag:\"Golden Gate\" rating: =3 fog");
        assert_eq!((rule.only_versions, rule.marks.min_rating, rule.marks.exactly), (true, 3, true));
        assert_eq!(describe(&rule.search), ["Tag: Golden Gate", "\u{201C}fog\u{201D}"]);
        assert!(AlbumRule::parse("is:blue").problem.is_some() && AlbumRule::parse("is:").problem.is_some());
        // Ordinary words are never taken.
        assert_eq!(AlbumRule::typed("this is virtual").search, "this is virtual");
    }

    #[test]
    fn each_part_of_a_typed_search_can_be_taken_out() {
        let check = |raw: &str, wanted: &[(&str, &str)]| {
            let found = typed_pieces(raw);
            assert_eq!(found.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>(), wanted, "{raw}");
        };
        check("type:raw is:virtual", &[("Type: raw", "is:virtual"), ("Virtual versions", "type:raw")]);
        check("is: virtual  Type:RAW", &[("Virtual versions", "Type:RAW"), ("Type: RAW", "is: virtual")]);
        check("tag:\"Golden Gate\" rating:4 fog flag:picked", &[
            ("Tag: Golden Gate", "rating:4 fog flag:picked"), ("4+ stars", "tag:\"Golden Gate\" fog flag:picked"),
            ("\u{201C}fog\u{201D}", "tag:\"Golden Gate\" rating:4 flag:picked"), ("Picked", "tag:\"Golden Gate\" rating:4 fog"),
        ]);
        // Plain words are one phrase, unless there is a `field:` among them.
        check(" golden gate ", &[("\u{201C}golden gate\u{201D}", "")]);
        check("golden gate rating:4", &[("\u{201C}golden gate\u{201D}", "rating:4"), ("4+ stars", "golden gate")]);
        check("golden gate type:jpg", &[("\u{201C}golden\u{201D}", "gate type:jpg"), ("\u{201C}gate\u{201D}", "golden type:jpg"), ("Type: jpg", "golden gate")]);
        // Still being typed, repeated or not understood.
        check("fog rating:", &[("\u{201C}fog\u{201D}", "rating:")]);
        check("type:raw tag:", &[("Type: raw", "tag:")]);
        check("rating:3 rating:4", &[("3+ stars", "rating:4"), ("\u{201C}rating:4\u{201D}", "rating:3")]);
        check("flag:blue", &[("\u{201C}flag:blue\u{201D}", "")]);
        check("caf\u{e9} \"type:jpg", &[("\u{201C}caf\u{e9}\u{201D}", "\"type:jpg"), ("Type: jpg", "caf\u{e9}")]);
        check("  ", &[]);
    }

    #[test]
    fn a_term_still_being_typed_is_left_out_of_a_search() {
        for (raw, search) in [("rating:", ""), ("fog flag:", "fog"), ("is: fog", "fog"), ("tag:lake rating:", "tag:lake")] {
            let rule = AlbumRule::typed(raw);
            assert_eq!((rule.search.as_str(), rule.narrows()), (search, false), "{raw}");
        }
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
