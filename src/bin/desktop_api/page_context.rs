use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) struct PageContext {
    pub(super) book: Value,
    pub(super) summary: Option<String>,
    roles: Vec<Option<DialogueRoles>>,
}

struct DialogueRoles {
    speaker: String,
    addressee: Option<String>,
    address_pair: Option<String>,
}

impl PageContext {
    /// Sources are in reading order and include preserved bubbles. The boolean
    /// marks which bubbles will be sent to the translator.
    pub(crate) fn from_lore<'a>(
        lore: &Value,
        page_number: usize,
        sources: impl IntoIterator<Item = (&'a str, bool)>,
    ) -> Self {
        let page_key = page_number.to_string();
        let page = &lore["page_context"][page_key.as_str()];
        let summary = page["summary"]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| text.chars().take(300).collect());
        let book = json!({
            "summary": lore["summary"],
            "characters": lore["characters"],
            "pronouns": lore["pronouns"],
            "glossary": lore["glossary"],
        });
        let mut result = Self {
            book,
            summary,
            roles: Vec::new(),
        };
        let Some(entries) = page["roles"].as_array() else {
            return result;
        };

        let sources = sources
            .into_iter()
            .map(|(source, translate)| (source_key(source), translate))
            .collect::<Vec<_>>();
        let mut positions = BTreeMap::<&str, Vec<usize>>::new();
        for (index, (key, _)) in sources.iter().enumerate() {
            positions.entry(key).or_default().push(index);
        }
        let mut pinned: Vec<Vec<DialogueRoles>> = (0..sources.len()).map(|_| Vec::new()).collect();
        for entry in entries {
            let Some(source) = entry["source"]
                .as_str()
                .filter(|text| !text.trim().is_empty())
            else {
                continue;
            };
            let Some(indices) = positions.get(source_key(source).as_str()) else {
                continue;
            };
            let index = match entry.get("occurrence") {
                Some(value) => value
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .and_then(|n| n.checked_sub(1))
                    .and_then(|n| indices.get(n).copied()),
                None if indices.len() == 1 => indices.first().copied(),
                None => None,
            };
            if let Some(index) = index
                && let Some(roles) = resolve_roles(lore, entry)
            {
                pinned[index].push(roles);
            }
        }
        result.roles = sources
            .into_iter()
            .zip(pinned)
            .filter(|((_, translate), _)| *translate)
            .map(|(_, mut roles)| if roles.len() == 1 { roles.pop() } else { None })
            .collect();
        result
    }

    pub(super) fn has_scene(&self) -> bool {
        self.summary.is_some() || self.roles.iter().any(Option::is_some)
    }

    pub(super) fn add_roles(&self, index: usize, line: &mut Value) {
        let Some(Some(roles)) = self.roles.get(index) else {
            return;
        };
        line["speaker"] = json!(roles.speaker);
        if let Some(addressee) = &roles.addressee {
            line["addressee"] = json!(addressee);
        }
        if let Some(pair) = &roles.address_pair {
            line["address_pair"] = json!(pair);
        }
    }
}

fn source_key(source: &str) -> String {
    let normalized = source
        .chars()
        .map(|c| match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(u32::from(c) - 0xfee0).unwrap_or(c),
            '’' | '‘' => '\'',
            _ => c,
        })
        .collect::<String>()
        .to_lowercase();
    let mut key = String::new();
    for part in normalized.split_whitespace() {
        if key
            .chars()
            .next_back()
            .zip(part.chars().next())
            .is_some_and(|(left, right)| {
                !crate::desktop_auto::is_cjk(left) && !crate::desktop_auto::is_cjk(right)
            })
        {
            key.push(' ');
        }
        key.push_str(part);
    }
    key
}

fn resolve_roles(lore: &Value, annotation: &Value) -> Option<DialogueRoles> {
    let speaker_id = annotation["speaker"].as_str()?;
    let speaker = character_name(lore, speaker_id)?.to_owned();
    let addressee_id = annotation["addressee"]
        .as_str()
        .filter(|id| character_name(lore, id).is_some());
    let addressee = addressee_id
        .and_then(|id| character_name(lore, id))
        .map(str::to_owned);
    let mut pairs = lore["pronouns"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| {
            entry["speaker"] == speaker_id && entry["addressee"].as_str() == addressee_id
        })
        .filter_map(|entry| entry["pair"].as_str());
    let address_pair = pairs
        .next()
        .filter(|chosen| addressee_id.is_some() && pairs.all(|other| other == *chosen))
        .map(str::to_owned);
    Some(DialogueRoles {
        speaker,
        addressee,
        address_pair,
    })
}

fn character_name<'a>(lore: &'a Value, id: &str) -> Option<&'a str> {
    lore["characters"]
        .as_array()?
        .iter()
        .find(|character| character["id"] == id)?["names"]
        .as_array()?
        .first()?
        .as_str()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigns_only_the_annotated_occurrence_in_full_reading_order() {
        let lore = json!({
          "characters": [{"id":"a","names":["Aki"]},{"id":"b","names":["Mei"]}],
          "pronouns": [{"speaker":"a","addressee":"b","pair":"chị / em"},
                        {"speaker":"b","addressee":"a","pair":"em / chị"}],
          "page_context": {"3":{"summary":"At the door.", "roles":[
              {"source":"Wait!","speaker":"b","addressee":"a"},
              {"source":"Wait!","occurrence":2,"speaker":"a","addressee":"b"},
              {"source":"我不去。","speaker":"b","addressee":"missing"}
          ]}}
        });
        let page = PageContext::from_lore(
            &lore,
            3,
            [
                ("Wait!", false),
                ("ＷＡＩＴ！", true),
                ("我不\n去。", true),
                ("Wait?", true),
            ],
        );
        assert_eq!(page.summary.as_deref(), Some("At the door."));
        let mut first = json!({});
        page.add_roles(0, &mut first);
        assert_eq!(
            first,
            json!({"speaker":"Aki","addressee":"Mei","address_pair":"chị / em"})
        );
        let mut second = json!({});
        page.add_roles(1, &mut second);
        assert_eq!(second, json!({"speaker":"Mei"}));
        let mut third = json!({});
        page.add_roles(2, &mut third);
        assert_eq!(third, json!({}));
        assert!(!PageContext::from_lore(&lore, 4, [("Wait!", true)]).has_scene());
    }
}
