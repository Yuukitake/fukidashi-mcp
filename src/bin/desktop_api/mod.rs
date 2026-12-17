use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};
use std::net::IpAddr;
use std::time::Duration;

const DEFAULT_ENDPOINT: &str = "https://tokenharbor.ai/v1";
const DEFAULT_MODEL: &str = "deepseek-v4.1-flash:free";
const DEFAULT_TARGET: &str = "Vietnamese";
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_ATTEMPTS: usize = 3;
const TRANSLATION_SYSTEM_PROMPT: &str = include_str!("translation.txt");
const CYRILLIC_CORRECTION_PROMPT: &str = "Regenerate the translations JSON. The previous Vietnamese output mixed Cyrillic letters into Latin-script words. Do not use Cyrillic characters inside Vietnamese words; check every result for homoglyph substitutions. Translate Japanese interjections naturally instead of romanizing them: ギャ can be rendered as a context-fitting Vietnamese exclamation such as Á!, not Gya. Preserve the original meaning, line indexes, agency, and concise natural phrasing. Return the complete JSON object only.";

#[derive(Clone)]
pub struct Settings {
    pub endpoint: String,
    pub key: String,
    pub model: String,
    pub target: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            endpoint: DEFAULT_ENDPOINT.to_owned(),
            key: std::env::var("FUKIDASHI_API_KEY").unwrap_or_default(),
            model: DEFAULT_MODEL.to_owned(),
            target: DEFAULT_TARGET.to_owned(),
        }
    }
}

/// Translate one result per input line using an OpenAI-compatible chat endpoint.
/// This synchronous API keeps desktop callers independent from an async runtime.
pub fn translate(
    settings: &Settings,
    lines: &[String],
    context: &[(String, String)],
) -> Result<Vec<String>> {
    if lines.is_empty() {
        return Ok(Vec::new());
    }
    if settings.target.trim().is_empty() {
        bail!("translation target language is empty");
    }

    let settings = settings.clone();
    let lines = lines.to_vec();
    let context = context.to_vec();
    if tokio::runtime::Handle::try_current().is_ok() {
        std::thread::Builder::new()
            .name("desktop-translation".to_owned())
            .spawn(move || run_async(settings, lines, context))
            .map_err(|_| anyhow!("could not start translation worker"))?
            .join()
            .map_err(|_| anyhow!("translation worker stopped unexpectedly"))?
    } else {
        run_async(settings, lines, context)
    }
}

fn run_async(
    settings: Settings,
    lines: Vec<String>,
    context: Vec<(String, String)>,
) -> Result<Vec<String>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| anyhow!("could not initialize translation runtime"))?;
    runtime.block_on(translate_async(&settings, &lines, &context))
}

async fn translate_async(
    settings: &Settings,
    lines: &[String],
    context: &[(String, String)],
) -> Result<Vec<String>> {
    let url = completions_url(&settings.endpoint)?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|_| anyhow!("could not initialize translation HTTP client"))?;

    let system_prompt = format!(
        "{}\n\nTarget language: {}.",
        TRANSLATION_SYSTEM_PROMPT.trim(),
        settings.target.trim()
    );
    let user_payload = json!({
        "lines": lines.iter().enumerate().map(|(index, text)| json!({"index": index, "text": text})).collect::<Vec<_>>(),
        "context": context.iter().map(|(source, translation)| json!({"source": source, "translation": translation})).collect::<Vec<_>>(),
    });
    let mut request = json!({
        "model": settings.model,
        "messages": [
            {"role": "system", "content": system_prompt},
            {"role": "user", "content": user_payload.to_string()},
        ],
        "temperature": 0.2,
    });
    if use_low_reasoning_for_tokenharbor_flash(settings) {
        request["reasoning_effort"] = json!("none");
    }

    for attempt in 0..MAX_ATTEMPTS {
        let mut builder = client.post(url.clone()).json(&request);
        if !settings.key.is_empty() {
            builder = builder.bearer_auth(&settings.key);
        }
        let response = match builder.send().await {
            Ok(response) => response,
            Err(error) if is_transient_error(&error) && attempt + 1 < MAX_ATTEMPTS => {
                tokio::time::sleep(retry_delay(attempt)).await;
                continue;
            }
            Err(error) if is_transient_error(&error) => {
                bail!("translation request failed after retries");
            }
            Err(_) => bail!("translation request failed"),
        };

        let status = response.status();
        if is_transient_status(status) {
            if attempt + 1 < MAX_ATTEMPTS {
                tokio::time::sleep(retry_delay(attempt)).await;
                continue;
            }
            bail!("translation service returned HTTP {status}");
        }
        if !status.is_success() {
            bail!("translation service returned HTTP {status}");
        }

        let body = read_limited(response).await?;
        let envelope: Value = serde_json::from_slice(&body)
            .map_err(|_| anyhow!("translation service returned invalid JSON"))?;
        let content = envelope
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first())
            .and_then(|choice| choice.get("message"))
            .and_then(|message| message.get("content"))
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("translation response did not contain message text"))?;
        let translations = parse_translations(content, lines)?
            .into_iter()
            .map(|text| normalize_translation_text(&settings.target, &text))
            .collect::<Vec<_>>();
        if needs_cyrillic_correction(&settings.target, &translations) {
            if attempt + 1 < MAX_ATTEMPTS {
                request["messages"]
                    .as_array_mut()
                    .expect("request messages are an array")
                    .push(json!({
                        "role": "user",
                        "content": CYRILLIC_CORRECTION_PROMPT,
                    }));
                tokio::time::sleep(retry_delay(attempt)).await;
                continue;
            }
            bail!("translation output contains mixed Cyrillic and Latin text");
        }
        return Ok(translations);
    }

    bail!("translation request failed after retries")
}

fn use_low_reasoning_for_tokenharbor_flash(settings: &Settings) -> bool {
    settings.model.trim() == DEFAULT_MODEL
        && reqwest::Url::parse(settings.endpoint.trim())
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .is_some_and(|host| host.eq_ignore_ascii_case("tokenharbor.ai"))
}

fn completions_url(endpoint: &str) -> Result<reqwest::Url> {
    let endpoint = endpoint.trim();
    let mut url = reqwest::Url::parse(endpoint)
        .map_err(|_| anyhow!("translation endpoint is not a valid URL"))?;
    let authority = endpoint
        .split_once("://")
        .map(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or_default())
        .unwrap_or_default();
    if authority.contains('@')
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        bail!("translation endpoint must not contain credentials, query, or fragment");
    }
    let local_http = url.scheme() == "http" && url.host_str().is_some_and(is_loopback_host);
    if url.scheme() != "https" && !local_http {
        bail!("translation endpoint must use HTTPS or loopback HTTP");
    }
    if url.host_str().is_none() {
        bail!("translation endpoint must include a host");
    }

    let path = url.path().trim_end_matches('/');
    if !path.ends_with("/chat/completions") {
        url.set_path(&format!("{path}/chat/completions"));
    }
    Ok(url)
}

fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

fn needs_cyrillic_correction(target: &str, translations: &[String]) -> bool {
    target.trim().eq_ignore_ascii_case("vietnamese")
        && translations
            .iter()
            .any(|translation| contains_mixed_cyrillic_latin_word(translation))
}

fn normalize_translation_text(target: &str, text: &str) -> String {
    if !target.trim().eq_ignore_ascii_case("vietnamese") {
        return text.to_owned();
    }
    text.chars()
        .map(|character| match character {
            '\u{3000}' => ' ',
            '\u{301C}' => '~',
            '\u{3001}' => ',',
            '\u{3002}' => '.',
            '\u{FF01}'..='\u{FF5E}' => {
                char::from_u32(character as u32 - 0xFEE0).unwrap_or(character)
            }
            _ => character,
        })
        .collect()
}

fn contains_mixed_cyrillic_latin_word(text: &str) -> bool {
    text.split(|character: char| !character.is_alphanumeric())
        .any(|word| {
            let mut has_cyrillic = false;
            let mut has_latin = false;
            for character in word.chars() {
                let codepoint = character as u32;
                has_cyrillic |= matches!(
                    codepoint,
                    0x0400..=0x052F | 0x1C80..=0x1C8F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F
                );
                has_latin |= character.is_ascii_alphabetic()
                    || matches!(codepoint, 0x00C0..=0x02AF | 0x1E00..=0x1EFF);
            }
            has_cyrillic && has_latin
        })
}

fn is_transient_error(error: &reqwest::Error) -> bool {
    error.is_timeout() || error.is_connect()
}

fn is_transient_status(status: reqwest::StatusCode) -> bool {
    matches!(status.as_u16(), 408 | 429 | 500 | 502 | 503 | 504)
}

fn retry_delay(attempt: usize) -> Duration {
    Duration::from_millis(250_u64.saturating_mul(1_u64 << attempt.min(3)))
}

async fn read_limited(mut response: reqwest::Response) -> Result<Vec<u8>> {
    if response
        .content_length()
        .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
    {
        bail!("translation response exceeded the size limit");
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| anyhow!("failed to read translation response"))?
    {
        if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            bail!("translation response exceeded the size limit");
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn strip_json_fence(content: &str) -> &str {
    let trimmed = content.trim();
    let Some(mut body) = trimmed.strip_prefix("\x60\x60\x60") else {
        return trimmed;
    };
    body = body.trim_start();
    if body
        .get(..4)
        .is_some_and(|language| language.eq_ignore_ascii_case("json"))
    {
        body = &body[4..];
    }
    body.trim()
        .strip_suffix("\x60\x60\x60")
        .unwrap_or(body.trim())
        .trim()
}

fn parse_translations(content: &str, input_lines: &[String]) -> Result<Vec<String>> {
    let content = strip_json_fence(content);
    let value: Value = serde_json::from_str(content)
        .map_err(|_| anyhow!("translation model output was not valid JSON"))?;
    let items = value
        .get("translations")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("translation JSON is missing the translations array"))?;
    if items.len() != input_lines.len() {
        bail!("translation count did not match the input line count");
    }

    let mut translations = vec![None; input_lines.len()];
    for item in items {
        let index = item
            .get("index")
            .and_then(Value::as_u64)
            .and_then(|index| usize::try_from(index).ok())
            .filter(|index| *index < input_lines.len())
            .ok_or_else(|| anyhow!("translation JSON contains an invalid line index"))?;
        let text = item
            .get("text")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("translation JSON contains a non-text result"))?;
        if !input_lines[index].trim().is_empty() && text.trim().is_empty() {
            bail!("translation JSON contains an empty result for a nonempty line");
        }
        if translations[index].replace(text.to_owned()).is_some() {
            bail!("translation JSON contains a duplicate line index");
        }
    }
    translations
        .into_iter()
        .map(|text| text.ok_or_else(|| anyhow!("translation JSON omitted an input line")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        Settings, completions_url, contains_mixed_cyrillic_latin_word, needs_cyrillic_correction,
        normalize_translation_text, parse_translations,
    };

    #[test]
    fn defaults_match_the_standalone_translation_service() {
        let settings = Settings::default();
        assert_eq!(settings.endpoint, "https://tokenharbor.ai/v1");
        assert_eq!(settings.model, "deepseek-v4.1-flash:free");
        assert_eq!(settings.target, "Vietnamese");
        assert_eq!(
            settings.key,
            std::env::var("FUKIDASHI_API_KEY").unwrap_or_default()
        );
    }

    #[test]
    fn endpoint_appends_chat_completions_and_allows_loopback_http() {
        assert_eq!(
            completions_url("https://example.test/v1").unwrap().as_str(),
            "https://example.test/v1/chat/completions"
        );
        assert_eq!(
            completions_url("http://127.0.0.1:9000/v1/")
                .unwrap()
                .as_str(),
            "http://127.0.0.1:9000/v1/chat/completions"
        );
    }

    #[test]
    fn endpoint_rejects_remote_http_credentials_query_and_fragment() {
        assert!(completions_url("http://example.test/v1").is_err());
        assert!(completions_url("https://user:secret@example.test/v1").is_err());
        assert!(completions_url("https://@example.test/v1").is_err());
        assert!(completions_url("https://example.test/v1?token=secret").is_err());
        assert!(completions_url("https://example.test/v1#fragment").is_err());
    }

    #[test]
    fn translations_are_reordered_by_index_and_count_is_exact() {
        let lines = vec!["first".to_owned(), "second".to_owned()];
        let output = parse_translations(
            r#"{"translations":[{"index":1,"text":"B"},{"index":0,"text":"A"}]}"#,
            &lines,
        )
        .unwrap();
        assert_eq!(output, vec!["A".to_owned(), "B".to_owned()]);
        assert!(
            parse_translations(r#"{"translations":[{"index":0,"text":"A"}]}"#, &lines).is_err()
        );
        assert!(
            parse_translations(
                r#"{"translations":[{"index":0,"text":"A"},{"index":0,"text":"B"}]}"#,
                &lines
            )
            .is_err()
        );
        assert!(
            parse_translations(
                r#"{"translations":[{"index":0,"text":"A"},{"index":3,"text":"B"}]}"#,
                &lines
            )
            .is_err()
        );
    }

    #[test]
    fn translations_accept_fenced_json_and_reject_empty_nonempty_results() {
        let lines = vec!["source".to_owned()];
        assert_eq!(
            parse_translations(
                "\x60\x60\x60json\n{\"translations\":[{\"index\":0,\"text\":\"target\"}]}\n\x60\x60\x60",
                &lines
            )
            .unwrap(),
            vec!["target".to_owned()]
        );
        assert!(
            parse_translations(r#"{"translations":[{"index":0,"text":" "}]}"#, &lines).is_err()
        );
    }

    #[test]
    fn translations_require_json_and_string_results() {
        let lines = vec!["source".to_owned()];
        assert!(parse_translations("not json", &lines).is_err());
        assert!(parse_translations(r#"{"translations":[{"index":0,"text":4}]}"#, &lines).is_err());
    }

    #[test]
    fn vietnamese_mixed_cyrillic_latin_words_trigger_correction() {
        let contaminated = "Gyа~~ Chuột!?".to_owned();
        let clean = "Gya~~ Chuột!?".to_owned();
        assert!(contains_mixed_cyrillic_latin_word(&contaminated));
        assert!(!contains_mixed_cyrillic_latin_word(&clean));
        assert!(needs_cyrillic_correction("Vietnamese", &[contaminated]));
        assert!(!needs_cyrillic_correction("English", &[clean]));
    }

    #[test]
    fn vietnamese_fullwidth_and_japanese_punctuation_is_normalized() {
        assert_eq!(
            normalize_translation_text("Vietnamese", "Á～～ Chuột！？　X、Y。"),
            "Á~~ Chuột!? X,Y."
        );
        assert_eq!(
            normalize_translation_text("Japanese", "Ａ　～、。"),
            "Ａ　～、。"
        );
    }

    #[test]
    #[ignore = "requires FUKIDASHI_API_KEY and a live translation service"]
    fn live_translation_preserves_agency_and_consent() {
        let lines = vec![
            "He raped her.".to_owned(),
            "She did not consent.".to_owned(),
            "She was raped by him.".to_owned(),
        ];
        let translations = super::translate(&Settings::default(), &lines, &[])
            .expect("live translation should return one translation per line");
        assert_eq!(translations.len(), lines.len());
        assert!(translations.iter().all(|text| !text.trim().is_empty()));
        let combined = translations.join("\n").to_lowercase();
        assert!(
            combined.contains("hiếp dâm") || combined.contains("cưỡng hiếp"),
            "Vietnamese output should preserve the explicit sexual violence"
        );
        for (index, translation) in translations.iter().enumerate() {
            println!("{index}: {translation}");
        }
    }
}
