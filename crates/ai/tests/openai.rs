use fixtype_ai::*;
use serde_json::{Value, json};
use std::time::Duration;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TEXT: &str = "helo ther";

fn provider(base: &str, key: Option<&str>, timeout: Duration) -> Provider {
    Provider::OpenAi(OpenAiCompatible::new(base, key, "llama3.1", timeout).unwrap())
}

fn answer(text: &str, finish: &str) -> Value {
    json!({"choices": [{"message": {"content": text}, "finish_reason": finish}]})
}

async fn server_replying(template: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(template)
        .mount(&server)
        .await;
    server
}

async fn rewrite(
    server: &MockServer,
    key: Option<&str>,
    timeout: Duration,
) -> Result<Vec<Rewrite>, AiError> {
    // A trailing slash in the address must not matter.
    let base = format!("{}/v1/", server.uri());
    provider(&base, key, timeout)
        .rewrite(Action::FixGrammar, TEXT)
        .await
}

const LONG: Duration = Duration::from_secs(5);

#[tokio::test]
async fn posts_chat_completion_with_schema() {
    let ok = ResponseTemplate::new(200).set_body_json(answer(r#"{"fixed":"Hello there"}"#, "stop"));
    let server = server_replying(ok).await;
    let got = rewrite(&server, None, LONG).await.unwrap();
    assert_eq!(
        got,
        [Rewrite {
            style: Style::Fixed,
            text: "Hello there".into()
        }]
    );

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert!(
        !requests[0].headers.contains_key("authorization"),
        "no key, no header"
    );
    let body: Value = requests[0].body_json().unwrap();
    assert_eq!(body["model"], "llama3.1");
    assert_eq!(
        body["messages"][0],
        json!({"role": "system", "content": instructions(Action::FixGrammar)})
    );
    assert_eq!(
        body["messages"][1],
        json!({"role": "user", "content": TEXT})
    );
    assert_eq!(body["response_format"]["type"], "json_schema");
    assert_eq!(
        body["response_format"]["json_schema"]["schema"],
        schema(Action::FixGrammar)
    );
}

#[tokio::test]
async fn sends_bearer_with_key() {
    let ok = ResponseTemplate::new(200).set_body_json(answer(r#"{"fixed":"Hello"}"#, "stop"));
    let server = server_replying(ok).await;
    rewrite(&server, Some("secret-key"), LONG).await.unwrap();
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests[0].headers["authorization"], "Bearer secret-key");
}

#[test]
fn plain_http_only_for_this_pc() {
    let accepted = |url| OpenAiCompatible::new(url, None, "m", LONG).is_ok();
    for url in [
        "http://localhost:11434/v1",
        "http://127.0.0.1:11434/v1",
        "http://[::1]:11434/v1",
        "https://example.com/v1",
    ] {
        assert!(accepted(url), "{url}");
    }
    for url in [
        "http://example.com/v1",
        "http://localhost.example.com/v1",
        "http://localhost@example.com/v1",
        "ftp://localhost/v1",
        "localhost:11434",
        "",
    ] {
        assert!(!accepted(url), "{url}");
    }
}

#[test]
fn knows_which_addresses_stay_on_this_pc() {
    assert!(is_this_pc("http://localhost:11434/v1"));
    assert!(is_this_pc("https://127.0.0.1/v1"));
    assert!(!is_this_pc("https://localhost.example.com/v1"));
    assert!(!is_this_pc("https://example.com/localhost"));
    assert!(!is_this_pc("nonsense"));
}

#[tokio::test]
async fn failures_map_correctly() {
    for (status, expected) in [
        (400, AiError::Unusable),
        (401, AiError::BadKey),
        (403, AiError::BadKey),
        (404, AiError::ModelMissing),
        (429, AiError::LimitReached),
        (503, AiError::Busy),
    ] {
        let server = server_replying(ResponseTemplate::new(status)).await;
        assert_eq!(
            rewrite(&server, None, LONG).await,
            Err(expected),
            "status {status}"
        );
    }
    for body in [
        answer(r#"{"fixed":"Hello"}"#, "length"),
        answer("not json", "stop"),
        json!({"choices": []}),
    ] {
        let server = server_replying(ResponseTemplate::new(200).set_body_json(&body)).await;
        assert_eq!(
            rewrite(&server, None, LONG).await,
            Err(AiError::Unusable),
            "{body}"
        );
    }
}

#[tokio::test]
async fn slow_and_missing_servers() {
    let server =
        server_replying(ResponseTemplate::new(200).set_delay(Duration::from_secs(2))).await;
    assert_eq!(
        rewrite(&server, None, Duration::from_millis(100)).await,
        Err(AiError::TimedOut)
    );

    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let p = provider(&format!("http://127.0.0.1:{port}/v1"), None, LONG);
    assert_eq!(
        p.rewrite(Action::FixGrammar, TEXT).await,
        Err(AiError::Offline)
    );
}

#[tokio::test]
async fn lists_models() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"data": [{"id": "llama3.1"}, {"id": "gemma4"}]})),
        )
        .mount(&server)
        .await;
    let p = provider(&format!("{}/v1", server.uri()), None, LONG);
    assert_eq!(p.models().await.unwrap(), ["llama3.1", "gemma4"]);
}
