use fixtype_ai::*;
use serde_json::{Value, json};
use std::time::Duration;
use wiremock::matchers::{method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

const MODEL: &str = "gemini-3.5-flash-lite";
const TEXT: &str = "helo ther";

fn provider(server: &MockServer, timeout: Duration) -> Provider {
    Provider::Gemini(Gemini::new(
        &format!("{}/v1beta", server.uri()),
        "secret-key",
        MODEL,
        timeout,
    ))
}

async fn reply(template: ResponseTemplate) -> Result<Vec<Rewrite>, AiError> {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(template)
        .mount(&server)
        .await;
    provider(&server, Duration::from_secs(5))
        .rewrite(Action::FixGrammar, TEXT)
        .await
}

fn answer(text: &str, finish: &str) -> Value {
    json!({"candidates": [{"content": {"parts": [{"text": text}]}, "finishReason": finish}]})
}

#[tokio::test]
async fn sends_one_request_with_all_styles() {
    let server = MockServer::start().await;
    let styles = r#"{"professional":"a","casual":"b","social":"c","polite":"d"}"#;
    Mock::given(method("POST"))
        .and(path(format!("/v1beta/models/{MODEL}:generateContent")))
        .respond_with(ResponseTemplate::new(200).set_body_json(answer(styles, "STOP")))
        .mount(&server)
        .await;

    let got = provider(&server, Duration::from_secs(5))
        .rewrite(Action::WritingStyle, TEXT)
        .await;
    assert_eq!(got.unwrap().len(), 4);

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].headers["x-goog-api-key"], "secret-key");
    assert!(!requests[0].url.as_str().contains("secret-key"));
    let body: Value = requests[0].body_json().unwrap();
    assert_eq!(body["contents"][0]["parts"][0]["text"], TEXT);
    assert_eq!(
        body["systemInstruction"]["parts"][0]["text"],
        instructions(Action::WritingStyle)
    );
    assert_eq!(
        body["generationConfig"]["responseMimeType"],
        "application/json"
    );
    assert_eq!(
        body["generationConfig"]["responseJsonSchema"],
        schema(Action::WritingStyle)
    );
}

#[tokio::test]
async fn error_replies_map_correctly() {
    let bad_key = json!({"error": {"code": 400, "status": "INVALID_ARGUMENT",
        "details": [{"@type": "type.googleapis.com/google.rpc.ErrorInfo", "reason": "API_KEY_INVALID"}]}});
    let other = json!({"error": {"code": 400, "status": "INVALID_ARGUMENT"}});
    for (status, body, expected) in [
        (400, &bad_key, AiError::BadKey),
        (400, &other, AiError::Unusable),
        (401, &other, AiError::BadKey),
        (403, &other, AiError::BadKey),
        (404, &other, AiError::ModelMissing),
        (429, &other, AiError::LimitReached),
        (500, &other, AiError::Busy),
        (503, &other, AiError::Busy),
    ] {
        let got = reply(ResponseTemplate::new(status).set_body_json(body)).await;
        assert_eq!(got, Err(expected), "status {status}");
    }
}

#[tokio::test]
async fn blocked_or_cut_off_replies_are_unusable() {
    for body in [
        json!({"promptFeedback": {"blockReason": "SAFETY"}}),
        json!({"candidates": []}),
        answer(r#"{"fixed":"Hello"}"#, "MAX_TOKENS"),
        answer("not json", "STOP"),
    ] {
        let got = reply(ResponseTemplate::new(200).set_body_json(&body)).await;
        assert_eq!(got, Err(AiError::Unusable), "{body}");
    }
}

#[tokio::test]
async fn slow_reply_times_out() {
    let server = MockServer::start().await;
    let slow = ResponseTemplate::new(200).set_delay(Duration::from_secs(2));
    Mock::given(method("POST"))
        .respond_with(slow)
        .mount(&server)
        .await;
    let p = provider(&server, Duration::from_millis(100));
    assert_eq!(
        p.rewrite(Action::FixGrammar, TEXT).await,
        Err(AiError::TimedOut)
    );
}

#[tokio::test]
async fn no_connection_is_offline() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let base = format!("http://127.0.0.1:{port}");
    let p = Provider::Gemini(Gemini::new(&base, "k", MODEL, Duration::from_secs(5)));
    assert_eq!(
        p.rewrite(Action::FixGrammar, TEXT).await,
        Err(AiError::Offline)
    );
}

#[tokio::test]
async fn never_follows_a_redirect_with_the_key() {
    let server = MockServer::start().await;
    let target = format!("{}/elsewhere", server.uri());
    Mock::given(path("/elsewhere"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(307).insert_header("location", target))
        .mount(&server)
        .await;
    let got = provider(&server, Duration::from_secs(5))
        .rewrite(Action::FixGrammar, TEXT)
        .await;
    assert_eq!(got, Err(AiError::Unusable));
}

#[tokio::test]
async fn lists_models_across_pages() {
    let server = MockServer::start().await;
    let model =
        |name: &str, does: &str| json!({"name": name, "supportedGenerationMethods": [does]});
    Mock::given(path("/v1beta/models"))
        .and(query_param_is_missing("pageToken"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "models": [model("models/gemini-3.5-flash-lite", "generateContent"), model("models/embed", "embedContent")],
            "nextPageToken": "p2"
        })))
        .mount(&server)
        .await;
    Mock::given(path("/v1beta/models"))
        .and(query_param("pageToken", "p2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "models": [model("models/gemini-3.8-flash", "generateContent")]
        })))
        .mount(&server)
        .await;
    let models = provider(&server, Duration::from_secs(5))
        .models()
        .await
        .unwrap();
    assert_eq!(models, ["gemini-3.5-flash-lite", "gemini-3.8-flash"]);
}

#[tokio::test]
async fn key_with_impossible_characters_is_a_bad_key() {
    let p = Provider::Gemini(Gemini::new(
        "http://127.0.0.1:9",
        "kéy\n",
        MODEL,
        Duration::from_secs(5),
    ));
    assert_eq!(p.models().await, Err(AiError::BadKey));
}
