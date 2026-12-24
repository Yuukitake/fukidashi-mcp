use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ops::Range;

pub(super) struct Requirement {
    source: String,
    forms: Vec<String>,
    name: bool,
}

impl Requirement {
    pub(super) fn satisfied(&self, translated: &str) -> bool {
        let text = normalized(translated);
        self.forms.iter().any(|form| {
            let form = normalized(form);
            occurrences(&text, &form).next().is_some()
        })
    }

    pub(super) fn hint(&self) -> Value {
        json!({"source": self.source, "accepted_forms": self.forms})
    }

    pub(super) fn review_note(&self) -> String {
        let label = if self.name {
            "Check character name"
        } else {
            "Check glossary term"
        };
        format!("{label} {} ({})", self.source, self.forms.join(" / "))
    }
}

fn normalized(value: &str) -> String {
    super::normalize_source_width(value)
        .to_lowercase()
        .replace(['-', '\u{2010}', '\u{2011}'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn latin_boundary(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '\u{00c0}'..='\u{024f}' | '\u{1e00}'..='\u{1eff}')
}

fn occurrences<'a>(text: &'a str, term: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
    let left = term.chars().next().is_some_and(latin_boundary);
    let right = term.chars().next_back().is_some_and(latin_boundary);
    text.match_indices(term).filter_map(move |(start, _)| {
        let end = start + term.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        (!term.is_empty()
            && !(left && before.is_some_and(char::is_alphanumeric))
            && !(right && after.is_some_and(char::is_alphanumeric)))
        .then_some(start..end)
    })
}

fn overlaps(first: &Range<usize>, second: &Range<usize>) -> bool {
    first.start < second.end && second.start < first.end
}

pub(super) fn for_line(lore: &Value, source: &str) -> Vec<Requirement> {
    let text = normalized(source);
    let mut terms = BTreeMap::<String, Requirement>::new();
    for entry in lore["glossary"].as_array().into_iter().flatten() {
        let (Some(src), Some(target)) = (entry["source"].as_str(), entry["target"].as_str()) else {
            continue;
        };
        let key = normalized(src);
        if normalized(target).is_empty() || occurrences(&text, &key).next().is_none() {
            continue;
        }
        let rule = terms.entry(key).or_insert_with(|| Requirement {
            source: src.to_owned(),
            forms: Vec::new(),
            name: false,
        });
        if !rule.forms.iter().any(|form| form == target) {
            rule.forms.push(target.to_owned());
        }
    }

    // An authored phrase takes precedence over a shorter glossary entry or
    // character alias at the same source position.
    let mut terms = terms.into_iter().collect::<Vec<_>>();
    terms.sort_by_key(|(term, _)| std::cmp::Reverse(term.len()));
    let mut requirements = Vec::new();
    let mut covered = Vec::new();
    for (term, rule) in terms {
        let unmatched = occurrences(&text, &term)
            .filter(|span| !covered.iter().any(|existing| overlaps(existing, span)))
            .collect::<Vec<_>>();
        if !unmatched.is_empty() {
            covered.extend(unmatched);
            requirements.push(rule);
        }
    }

    for character in lore["characters"].as_array().into_iter().flatten() {
        let names = character["names"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>();
        let forms = names
            .iter()
            .filter(|alias| {
                let alias = normalized(alias);
                alias.chars().any(|c| c.is_alphabetic())
                    && alias
                        .chars()
                        .all(|c| matches!(c, ' ' | '.' | '\'' | '’') || latin_boundary(c))
            })
            .map(|alias| (*alias).to_owned())
            .collect::<Vec<_>>();
        if forms.is_empty() {
            continue;
        }
        if let Some(alias) = names.iter().find(|alias| {
            occurrences(&text, &normalized(alias))
                .any(|span| !covered.iter().any(|existing| overlaps(existing, &span)))
        }) {
            if let Some(existing) = requirements
                .iter_mut()
                .find(|rule| rule.name && normalized(&rule.source) == normalized(alias))
            {
                for form in forms {
                    if !existing.forms.contains(&form) {
                        existing.forms.push(form);
                    }
                }
            } else {
                requirements.push(Requirement {
                    source: (*alias).to_owned(),
                    forms,
                    name: true,
                });
            }
        }
    }
    requirements
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_only_names_and_terms_present_in_the_line() {
        let lore = json!({
            "characters": [{"names": ["Kenta", "健太"]}, {"names": ["Ann"]}],
            "glossary": [{"source": "strap-on", "target": "đồ giả có đai"}]
        });
        let rules = for_line(&lore, "ANNOUNCEMENT: 健太 took the STRAP‑ON.");
        assert_eq!(rules.len(), 2);
        assert!(
            rules
                .iter()
                .all(|rule| rule.satisfied("Kenta lấy đồ giả có đai."))
        );
        assert_eq!(
            rules
                .iter()
                .filter(|rule| !rule.satisfied("Cậu lấy đồ giả có đai."))
                .count(),
            1
        );
    }

    #[test]
    fn longer_glossary_phrase_wins_at_the_same_position() {
        let lore = json!({"glossary": [
            {"source": "club", "target": "câu lạc bộ"},
            {"source": "Lantern Club", "target": "Hội Đèn Lồng"}
        ]});
        let rules = for_line(&lore, "Lantern Club.");
        assert_eq!(rules.len(), 1);
        assert!(rules[0].satisfied("HỘI ĐÈN LỒNG"));
        assert_eq!(for_line(&lore, "This club is named Lantern Club.").len(), 2);
    }
}
