use fixtype_ai::*;
use serde_json::json;

#[test]
fn style_schema_requires_all_four() {
    let s = schema(Action::WritingStyle);
    assert_eq!(
        s["required"],
        json!(["professional", "casual", "social", "polite"])
    );
    assert_eq!(s["additionalProperties"], json!(false));
    assert_eq!(s["properties"]["polite"]["type"], json!("string"));
    assert_eq!(schema(Action::FixGrammar)["required"], json!(["fixed"]));
}

#[test]
fn parses_in_fixed_order() {
    let raw = r#"{"social":"s","polite":"po","professional":"pr","casual":"c"}"#;
    let rewrites = parse_rewrites(Action::WritingStyle, raw).unwrap();
    let got: Vec<_> = rewrites
        .iter()
        .map(|r| (r.style, r.text.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (Style::Professional, "pr"),
            (Style::Casual, "c"),
            (Style::Social, "s"),
            (Style::Polite, "po")
        ]
    );
}

#[test]
fn missing_or_blank_style_is_unusable() {
    for raw in [
        r#"{"professional":"p","casual":"c","social":"s"}"#,
        r#"{"professional":"p","casual":"c","social":"s","polite":"  "}"#,
        r#"{"professional":"p","casual":"c","social":"s","polite":7}"#,
        "sorry, I can't",
        "",
    ] {
        assert_eq!(
            parse_rewrites(Action::WritingStyle, raw),
            Err(AiError::Unusable),
            "{raw}"
        );
    }
}

#[test]
fn accepts_fenced_json() {
    let raw = "```json\n{\"fixed\":\"Hello {you}\"}\n```";
    let rewrites = parse_rewrites(Action::FixGrammar, raw).unwrap();
    assert_eq!(
        rewrites,
        [Rewrite {
            style: Style::Fixed,
            text: "Hello {you}".into()
        }]
    );
}

#[test]
fn picks_newest_stable_flash_lite() {
    let pick = |names: &[&str]| {
        pick_default_model(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>())
    };
    let all = [
        "gemini-3.1-flash-lite",
        "gemini-3.5-flash-lite",
        "gemini-3.8-flash",
        "gemini-9-flash-lite-preview",
        "gemini-9-flash-image",
    ];
    assert_eq!(pick(&all).as_deref(), Some("gemini-3.5-flash-lite"));
    assert_eq!(
        pick(&["gemini-3.5-flash-lite", "gemini-10-flash-lite"]).as_deref(),
        Some("gemini-10-flash-lite")
    );
    assert_eq!(
        pick(&["gemini-3.6-flash", "gemini-3.8-flash"]).as_deref(),
        Some("gemini-3.8-flash")
    );
    assert_eq!(pick(&["gemini-9-flash-image", "gemini-helium"]), None);
}

#[test]
fn each_action_only_describes_its_own_fields() {
    let fix = instructions(Action::FixGrammar);
    assert!(fix.contains("fixed:") && !fix.contains("professional:"));
    let style = instructions(Action::WritingStyle);
    for name in ["professional:", "casual:", "social:", "polite:"] {
        assert!(style.contains(name));
    }
    assert!(!style.contains("fixed:"));
}
