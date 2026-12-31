use crate::{Action, AiError, Rewrite, http, instructions, parse_rewrites, schema};
use reqwest::{Client, RequestBuilder, Url};
use serde_json::json;
use std::time::Duration;

/// The address isn't safe or isn't an address: plain http is only for this PC.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BadAddress;

/// Any service that copies OpenAI's chat API, including Ollama on this PC.
pub struct OpenAiCompatible {
    client: Client,
    base_url: String,
    key: Option<String>,
    model: String,
}

impl OpenAiCompatible {
    pub fn new(
        base_url: &str,
        key: Option<&str>,
        model: &str,
        timeout: Duration,
    ) -> Result<Self, BadAddress> {
        let url = Url::parse(base_url).map_err(|_| BadAddress)?;
        let local = is_this_pc(base_url);
        match url.scheme() {
            "https" => {}
            "http" if local => {}
            _ => return Err(BadAddress),
        }
        Ok(Self {
            // A proxy can't reach a server on this PC.
            client: http::client(timeout, !local),
            base_url: base_url.trim_end_matches('/').into(),
            key: key.filter(|k| !k.is_empty()).map(String::from),
            model: model.into(),
        })
    }

    fn with_key(&self, request: RequestBuilder) -> RequestBuilder {
        match &self.key {
            Some(key) => request.bearer_auth(key),
            None => request,
        }
    }

    pub(crate) async fn rewrite(
        &self,
        action: Action,
        text: &str,
    ) -> Result<Vec<Rewrite>, AiError> {
        let body = json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": instructions(action)},
                {"role": "user", "content": text},
            ],
            "response_format": {
                "type": "json_schema",
                "json_schema": {"name": "rewrites", "strict": true, "schema": schema(action)},
            },
        });
        let request = self
            .client
            .post(format!("{}/chat/completions", self.base_url))
            .json(&body);
        let reply = http::send(self.with_key(request)).await?;
        let choice = &reply["choices"][0];
        if choice["finish_reason"] == "length" {
            return Err(AiError::Unusable);
        }
        parse_rewrites(
            action,
            choice["message"]["content"].as_str().unwrap_or_default(),
        )
    }

    pub(crate) async fn models(&self) -> Result<Vec<String>, AiError> {
        let request = self.client.get(format!("{}/models", self.base_url));
        let reply = http::send(self.with_key(request)).await?;
        let models = reply["data"].as_array().into_iter().flatten();
        Ok(models
            .filter_map(|m| m["id"].as_str().map(String::from))
            .collect())
    }
}

/// True if text sent to this address stays on this computer.
pub fn is_this_pc(base_url: &str) -> bool {
    Url::parse(base_url)
        .is_ok_and(|url| matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))
}
