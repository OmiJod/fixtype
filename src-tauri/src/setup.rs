//! First launch and the Settings page.

use crate::hotkey::HotkeyError;
use crate::message::{Problem, UiError};
use crate::settings::{ProviderKind, Settings};
use crate::{Config, secret};
use fixtype_ai::{
    Action, AiError, GEMINI_BASE, Gemini, OpenAiCompatible, Provider, is_this_pc,
    pick_default_model,
};
use serde::{Deserialize, Serialize};
use std::time::Duration;

const ONLINE_TIMEOUT: Duration = Duration::from_secs(30);
/// Local models can take a while to load.
const LOCAL_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Serialize)]
pub struct SettingsView {
    pub settings: Settings,
    pub has_gemini_key: bool,
    pub has_other_key: bool,
    pub first_run: bool,
    pub problem: Option<UiError>,
}

#[derive(Clone, Deserialize)]
pub struct Draft {
    pub settings: Settings,
    /// `None` keeps the saved key.
    pub new_key: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct TestResult {
    pub models: Vec<String>,
    pub chosen: String,
    /// Why the test rewrite failed. The user can pick another model and try again.
    pub problem: Option<UiError>,
}

pub fn view(config: &Config, hotkey_works: bool) -> SettingsView {
    let has_key = |kind| secret::load_key(&config.dir, kind).is_some();
    // Cloned on its own line so the lock is released before is_set_up needs it.
    let settings = config.settings.lock().unwrap().clone();
    SettingsView {
        settings,
        has_gemini_key: has_key(ProviderKind::Gemini),
        has_other_key: has_key(ProviderKind::Other),
        first_run: !is_set_up(config),
        problem: (!hotkey_works).then(|| Problem::HotkeyTaken.into()),
    }
}

/// True once the chosen AI has everything it needs to be asked.
pub fn is_set_up(config: &Config) -> bool {
    let settings = config.settings.lock().unwrap().clone();
    let key = secret::load_key(&config.dir, settings.provider);
    !settings.model.is_empty() && provider(&settings, key, GEMINI_BASE).is_ok()
}

/// The AI these settings ask for.
pub fn provider(
    settings: &Settings,
    key: Option<String>,
    gemini_base: &str,
) -> Result<Provider, Problem> {
    match settings.provider {
        ProviderKind::Gemini => {
            let key = key.ok_or(Problem::Ai(AiError::BadKey, ProviderKind::Gemini))?;
            let gemini = Gemini::new(gemini_base, &key, &settings.model, ONLINE_TIMEOUT);
            Ok(Provider::Gemini(gemini))
        }
        ProviderKind::Other => {
            let url = &settings.other_url;
            let timeout = if is_this_pc(url) {
                LOCAL_TIMEOUT
            } else {
                ONLINE_TIMEOUT
            };
            OpenAiCompatible::new(url, key.as_deref(), &settings.model, timeout)
                .map(Provider::OpenAi)
                .map_err(|_| Problem::BadAddress)
        }
    }
}

/// Lists the models, picks one, and tries a small rewrite. Google says that
/// listing models doesn't prove a key can be used. Saves nothing.
pub async fn check(
    config: &Config,
    draft: &Draft,
    gemini_base: &str,
) -> Result<TestResult, Problem> {
    let key = key_for(config, draft);
    let mut settings = draft.settings.clone();
    let failed = |error| Problem::Ai(error, draft.settings.provider);

    let models = provider(&settings, key.clone(), gemini_base)?
        .models()
        .await
        .map_err(failed)?;
    if !models.contains(&settings.model) {
        settings.model = match settings.provider {
            ProviderKind::Gemini => pick_default_model(&models),
            ProviderKind::Other => models.first().cloned(),
        }
        .ok_or(failed(AiError::ModelMissing))?;
    }
    let rewrite = provider(&settings, key, gemini_base)?
        .rewrite(Action::FixGrammar, "helo")
        .await;
    let problem = rewrite.err().map(|error| failed(error).into());
    Ok(TestResult {
        models,
        chosen: settings.model,
        problem,
    })
}

/// Saves everything, or changes nothing.
pub fn save(
    config: &Config,
    draft: Draft,
    set_hotkey: impl Fn(&str) -> Result<(), HotkeyError>,
) -> Result<Settings, Problem> {
    let key = key_for(config, &draft);
    let mut new = draft.settings;
    if new.provider == ProviderKind::Gemini {
        // The saved key for another AI belongs to the saved address, so keep them together.
        new.other_url = config.settings.lock().unwrap().other_url.clone();
    }
    match provider(&new, key.clone(), GEMINI_BASE) {
        Err(Problem::BadAddress) => return Err(Problem::BadAddress),
        Err(_) => return Err(Problem::NotTested),
        Ok(_) if new.model.is_empty() => return Err(Problem::NotTested),
        Ok(_) => {}
    }
    set_hotkey(&new.hotkey).map_err(|error| match error {
        HotkeyError::Taken => Problem::HotkeyTaken,
        HotkeyError::Invalid => Problem::HotkeyInvalid,
    })?;

    let old_key = secret::load_key(&config.dir, new.provider).unwrap_or_default();
    let mut current = config.settings.lock().unwrap();
    let saved = secret::store_key(
        &config.dir,
        new.provider,
        key.as_deref().unwrap_or_default(),
    )
    .and_then(|()| new.save(&config.dir));
    if saved.is_err() {
        let _ = secret::store_key(&config.dir, new.provider, &old_key);
        let _ = set_hotkey(&current.hotkey);
        return Err(Problem::SaveFailed);
    }
    *current = new.clone();
    Ok(new)
}

/// The key typed on the page, or else the saved one. A saved key for another AI
/// only goes with the address it was saved for.
fn key_for(config: &Config, draft: &Draft) -> Option<String> {
    let typed = draft.new_key.as_deref().unwrap_or_default().trim();
    if !typed.is_empty() {
        return Some(typed.into());
    }
    let new = &draft.settings;
    let new_address = new.other_url != config.settings.lock().unwrap().other_url;
    if new.provider == ProviderKind::Other && new_address {
        return None;
    }
    secret::load_key(&config.dir, new.provider)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::{load_key, store_key};
    use serde_json::{Value, json};
    use std::cell::RefCell;
    use std::sync::Mutex;
    use tempfile::TempDir;
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn config(settings: Settings) -> (TempDir, Config) {
        let dir = tempfile::tempdir().unwrap();
        let config = Config {
            dir: dir.path().into(),
            settings: Mutex::new(settings),
        };
        (dir, config)
    }

    fn gemini(model: &str) -> Settings {
        Settings {
            model: model.into(),
            ..Default::default()
        }
    }

    fn other(url: &str, model: &str) -> Settings {
        Settings {
            provider: ProviderKind::Other,
            other_url: url.into(),
            model: model.into(),
            ..Default::default()
        }
    }

    fn draft(settings: Settings, key: Option<&str>) -> Draft {
        Draft {
            settings,
            new_key: key.map(String::from),
        }
    }

    async fn fake_gemini(rewrite: ResponseTemplate) -> MockServer {
        let server = MockServer::start().await;
        let models = json!({"models": [
            {"name": "models/gemini-3.5-flash-lite", "supportedGenerationMethods": ["generateContent"]},
            {"name": "models/gemini-3.8-flash", "supportedGenerationMethods": ["generateContent"]}
        ]});
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_json(models))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .respond_with(rewrite)
            .mount(&server)
            .await;
        server
    }

    fn good_rewrite() -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(json!({"candidates": [
            {"content": {"parts": [{"text": "{\"fixed\":\"hello\"}"}]}, "finishReason": "STOP"}
        ]}))
    }

    #[test]
    fn saved_key_never_reaches_the_page() {
        let (_dir, config) = config(gemini("m"));
        store_key(&config.dir, ProviderKind::Gemini, "secret-key").unwrap();
        let view = view(&config, true);
        assert!(view.has_gemini_key && !view.has_other_key && !view.first_run);
        assert!(!serde_json::to_string(&view).unwrap().contains("secret-key"));
    }

    #[test]
    fn view_reports_a_hotkey_that_does_not_work() {
        let (_dir, config) = config(Settings::default());
        assert!(view(&config, true).problem.is_none());
        let message = view(&config, false).problem.unwrap().message;
        assert_eq!(
            message,
            "Another program already uses this hotkey. Choose a different one."
        );
    }

    #[test]
    fn setup_is_needed_until_the_provider_can_work() {
        let (_dir, c) = config(Settings::default());
        assert!(!is_set_up(&c), "no key and no model");
        store_key(&c.dir, ProviderKind::Gemini, "k").unwrap();
        assert!(!is_set_up(&c), "no model");
        c.settings.lock().unwrap().model = "m".into();
        assert!(is_set_up(&c));

        let (_dir, c) = config(other("http://localhost:11434/v1", "llama"));
        assert!(is_set_up(&c), "a local AI needs no key");
        let (_dir, c) = config(other("http://example.com/v1", "llama"));
        assert!(!is_set_up(&c));
    }

    #[tokio::test]
    async fn test_does_a_real_rewrite() {
        let server = fake_gemini(good_rewrite()).await;
        let (_dir, config) = config(Settings::default());
        let result = check(
            &config,
            &draft(gemini(""), Some(" new-key ")),
            &server.uri(),
        )
        .await
        .unwrap();
        assert_eq!(result.chosen, "gemini-3.5-flash-lite");
        assert_eq!(result.models, ["gemini-3.5-flash-lite", "gemini-3.8-flash"]);

        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 2);
        assert!(
            requests
                .iter()
                .all(|r| r.headers["x-goog-api-key"] == "new-key")
        );
        assert!(requests[1].url.path().contains("gemini-3.5-flash-lite"));
        let body: Value = requests[1].body_json().unwrap();
        assert_eq!(body["contents"][0]["parts"][0]["text"], "helo");
        assert_eq!(
            load_key(&config.dir, ProviderKind::Gemini),
            None,
            "testing saves nothing"
        );
    }

    #[tokio::test]
    async fn test_keeps_the_chosen_model_if_it_exists() {
        let server = fake_gemini(good_rewrite()).await;
        let (_dir, config) = config(Settings::default());
        store_key(&config.dir, ProviderKind::Gemini, "saved").unwrap();
        let chosen = check(
            &config,
            &draft(gemini("gemini-3.8-flash"), None),
            &server.uri(),
        )
        .await
        .unwrap()
        .chosen;
        assert_eq!(chosen, "gemini-3.8-flash");
        let chosen = check(&config, &draft(gemini("gone"), None), &server.uri())
            .await
            .unwrap()
            .chosen;
        assert_eq!(chosen, "gemini-3.5-flash-lite");
    }

    #[tokio::test]
    async fn key_that_lists_models_but_cannot_rewrite_fails() {
        let server = fake_gemini(ResponseTemplate::new(403)).await;
        let (_dir, config) = config(Settings::default());
        let result = check(&config, &draft(gemini(""), Some("k")), &server.uri())
            .await
            .unwrap();
        assert_eq!(result.problem.unwrap().message, "Your API key didn't work");
    }

    #[tokio::test]
    async fn models_are_listed_even_when_the_current_one_is_used_up() {
        let server = fake_gemini(ResponseTemplate::new(429)).await;
        let (_dir, config) = config(gemini("gemini-3.8-flash"));
        let result = check(
            &config,
            &draft(gemini("gemini-3.8-flash"), Some("k")),
            &server.uri(),
        )
        .await
        .unwrap();
        assert_eq!(result.models, ["gemini-3.5-flash-lite", "gemini-3.8-flash"]);
        assert_eq!(result.chosen, "gemini-3.8-flash");
        assert!(result.problem.unwrap().message.contains("free limit"));
    }

    #[test]
    fn saving_gemini_does_not_move_another_ais_key_to_a_new_address() {
        let (_dir, config) = config(other("https://old.example/v1", "m"));
        store_key(&config.dir, ProviderKind::Other, "secret").unwrap();
        let typed = Settings {
            other_url: "https://new.example/v1".into(),
            ..gemini("m")
        };
        save(&config, draft(typed, Some("k")), |_| Ok(())).unwrap();
        assert_eq!(
            config.settings.lock().unwrap().other_url,
            "https://old.example/v1"
        );

        let at_new = draft(other("https://new.example/v1", "m"), None);
        assert_eq!(key_for(&config, &at_new), None);
    }

    #[tokio::test]
    async fn saved_key_is_not_sent_to_a_new_address() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        let old = other("https://old.example/v1", "m");
        let (_dir, config) = config(old);
        store_key(&config.dir, ProviderKind::Other, "secret").unwrap();
        let _ = check(&config, &draft(other(&server.uri(), "m"), None), "").await;
        let requests = server.received_requests().await.unwrap();
        assert!(!requests[0].headers.contains_key("authorization"));

        save(&config, draft(other(&server.uri(), "m"), None), |_| Ok(())).unwrap();
        assert_eq!(load_key(&config.dir, ProviderKind::Other), None);
    }

    #[test]
    fn save_stores_everything() {
        let (_dir, config) = config(Settings::default());
        let new = Settings {
            hotkey: "Ctrl+Alt+J".into(),
            ..gemini("m")
        };
        let asked = RefCell::new(vec![]);
        save(&config, draft(new.clone(), Some(" key\n")), |h| {
            asked.borrow_mut().push(h.to_string());
            Ok(())
        })
        .unwrap();
        assert_eq!(*asked.borrow(), ["Ctrl+Alt+J"]);
        assert_eq!(
            load_key(&config.dir, ProviderKind::Gemini).as_deref(),
            Some("key")
        );
        assert_eq!(Settings::load(&config.dir), new);
        assert_eq!(*config.settings.lock().unwrap(), new);
        // Saving again without typing a key keeps it.
        save(&config, draft(new, None), |_| Ok(())).unwrap();
        assert_eq!(
            load_key(&config.dir, ProviderKind::Gemini).as_deref(),
            Some("key")
        );
    }

    #[test]
    fn failed_hotkey_change_keeps_everything() {
        for (error, expected) in [
            (HotkeyError::Taken, Problem::HotkeyTaken),
            (HotkeyError::Invalid, Problem::HotkeyInvalid),
        ] {
            let (_dir, config) = config(Settings::default());
            let new = Settings {
                hotkey: "Ctrl+Alt+J".into(),
                ..gemini("m")
            };
            assert_eq!(
                save(&config, draft(new, Some("key")), |_| Err(error)),
                Err(expected)
            );
            assert_eq!(std::fs::read_dir(&config.dir).unwrap().count(), 0);
            assert_eq!(*config.settings.lock().unwrap(), Settings::default());
        }
    }

    #[test]
    fn save_needs_a_working_setup() {
        let (_dir, config) = config(Settings::default());
        let refuse = |_: &str| -> Result<(), HotkeyError> { panic!("must not touch the hotkey") };
        assert_eq!(
            save(&config, draft(gemini("m"), None), refuse),
            Err(Problem::NotTested)
        );
        assert_eq!(
            save(&config, draft(gemini(""), Some("k")), refuse),
            Err(Problem::NotTested)
        );
        assert_eq!(
            save(
                &config,
                draft(other("http://example.com", "m"), None),
                refuse
            ),
            Err(Problem::BadAddress)
        );
    }
}
