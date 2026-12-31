use crate::{Action, AiError, Rewrite, http, instructions, parse_rewrites, schema};
use reqwest::Client;
use serde_json::{Value, json};
use std::time::Duration;

pub const GEMINI_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";

const KEY_HEADER: &str = "x-goog-api-key";
/// More than enough, and stops a broken server from looping forever.
const MAX_MODEL_PAGES: usize = 20;

pub struct Gemini {
    client: Client,
    base_url: String,
    key: String,
    model: String,
}

impl Gemini {
    pub fn new(base_url: &str, key: &str, model: &str, timeout: Duration) -> Self {
        Self {
            client: http::client(timeout, true),
            base_url: base_url.trim_end_matches('/').into(),
            key: key.into(),
            model: model.into(),
        }
    }

    pub(crate) async fn rewrite(
        &self,
        action: Action,
        text: &str,
    ) -> Result<Vec<Rewrite>, AiError> {
        let valid = |c: char| c.is_ascii_alphanumeric() || "-._".contains(c);
        if self.model.is_empty() || !self.model.chars().all(valid) {
            return Err(AiError::ModelMissing);
        }
        let url = format!("{}/models/{}:generateContent", self.base_url, self.model);
        let body = json!({
            "systemInstruction": {"parts": [{"text": instructions(action)}]},
            "contents": [{"role": "user", "parts": [{"text": text}]}],
            "generationConfig": {
                "responseMimeType": "application/json",
                "responseJsonSchema": schema(action),
            },
        });
        let request = self
            .client
            .post(url)
            .header(KEY_HEADER, &self.key)
            .json(&body);
        let reply = http::send(request).await?;

        let answer = &reply["candidates"][0];
        if answer["finishReason"] != "STOP" {
            return Err(AiError::Unusable);
        }
        let parts = answer["content"]["parts"]
            .as_array()
            .ok_or(AiError::Unusable)?;
        let raw: String = parts
            .iter()
            .filter(|part| part["thought"] != Value::Bool(true))
            .filter_map(|part| part["text"].as_str())
            .collect();
        parse_rewrites(action, &raw)
    }

    pub(crate) async fn models(&self) -> Result<Vec<String>, AiError> {
        let mut names = vec![];
        let mut page = String::new();
        for _ in 0..MAX_MODEL_PAGES {
            let mut request = self
                .client
                .get(format!("{}/models", self.base_url))
                .header(KEY_HEADER, &self.key)
                .query(&[("pageSize", "1000")]);
            if !page.is_empty() {
                request = request.query(&[("pageToken", &page)]);
            }
            let reply = http::send(request).await?;
            for model in reply["models"].as_array().into_iter().flatten() {
                let writes_text = model["supportedGenerationMethods"]
                    .as_array()
                    .is_some_and(|methods| methods.iter().any(|m| m == "generateContent"));
                if let Some(name) = model["name"].as_str().filter(|_| writes_text) {
                    names.push(name.trim_start_matches("models/").to_string());
                }
            }
            match reply["nextPageToken"].as_str() {
                Some(next) if !next.is_empty() => page = next.into(),
                _ => break,
            }
        }
        Ok(names)
    }
}
