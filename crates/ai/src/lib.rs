//! Asks an AI to rewrite text. Knows nothing about windows or the clipboard.

mod gemini;
mod http;
mod openai;
mod prompt;

pub use gemini::{GEMINI_BASE, Gemini};
pub use openai::{BadAddress, OpenAiCompatible, is_this_pc};
pub use prompt::{instructions, parse_rewrites, pick_default_model, schema};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    FixGrammar,
    WritingStyle,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    Fixed,
    Professional,
    Casual,
    Social,
    Polite,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct Rewrite {
    pub style: Style,
    pub text: String,
}

/// Why a request failed. Never carries the reply, which could contain the user's text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AiError {
    BadKey,
    LimitReached,
    Offline,
    TimedOut,
    Busy,
    ModelMissing,
    Unusable,
}

pub enum Provider {
    Gemini(Gemini),
    OpenAi(OpenAiCompatible),
}

impl Provider {
    pub async fn rewrite(&self, action: Action, text: &str) -> Result<Vec<Rewrite>, AiError> {
        match self {
            Self::Gemini(p) => p.rewrite(action, text).await,
            Self::OpenAi(p) => p.rewrite(action, text).await,
        }
    }

    pub async fn models(&self) -> Result<Vec<String>, AiError> {
        match self {
            Self::Gemini(p) => p.models().await,
            Self::OpenAi(p) => p.models().await,
        }
    }
}
