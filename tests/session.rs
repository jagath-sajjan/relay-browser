use relay::session::{
    Engine, Entry, Event, MAX_BYTES, MAX_DURATION_MS, MAX_EVENTS, Session, Source,
};
use serde_json::{Value, json};

const SAMPLE: &[u8] = include_bytes!("../fixtures/express.relay");

#[test]
fn portable_round_trip() {
    let mut session = Session::from_bytes(SAMPLE).unwrap();
    assert_eq!(session.events.len(), 3);
    for engine in [Engine::Webkit, Engine::Webview2] {
        session.engine = engine;
        let bytes = session.to_bytes().unwrap();
        assert_eq!(Session::from_bytes(&bytes), Ok(session.clone()));
    }
}

#[test]
fn strict_schema_and_privacy_on_import_and_export() {
    for (path, replacement) in [
        ("/version", json!(2)),
        ("/origin", json!("http://localhost/")),
        ("/origin", json!("http://a:b@localhost")),
        ("/origin", json!("https://invalid.test")),
        ("/initial_page", json!("//localhost:9100")),
        ("/initial_page", json!("/page?credential=x")),
        ("/initial_page", json!("/user#secret")),
        ("/viewport/width", json!(4097)),
        ("/viewport/height", json!(-1)),
        ("/engine", json!("unknown")),
        ("/engine", json!({"webkit":null})),
        ("/events/0/event/kind", json!({"click":null})),
        ("/events/0/event/target/by", json!({"id":null})),
        ("/events/2/event/source", json!({"fetch":null})),
        ("/events/0/at_ms", json!(MAX_DURATION_MS + 1)),
        ("/events/1/at_ms", json!(0)),
        ("/events/0/event/target/tag", json!("a>button")),
        ("/events/0/event/target/by", json!("name")),
        ("/events/0/event/target/value", json!("x], input")),
        ("/events/0/event/target/value", json!("token123")),
        (
            "/events/1/event",
            json!({"kind": "script", "value": "invalid"}),
        ),
        (
            "/events/1/event",
            json!({"kind":"navigate", "page":"/%2ftest", "via":"open"}),
        ),
        (
            "/events/1/event",
            json!({"kind":"click", "target":null, "text":"private"}),
        ),
        ("/events/2/event/status", json!(200)),
        ("/events/2/event/source", json!("body")),
        ("/events/2/event/path", json!("/api/password")),
        ("/events/2/event/link/click", json!(0)),
        ("/events/2/event/link/click", json!(3)),
        ("/events/2/event/link/click", json!(u64::MAX)),
        ("/events/2/event/link/evidence", json!("guess")),
    ] {
        let mut value: Value = serde_json::from_slice(SAMPLE).unwrap();
        *value.pointer_mut(path).unwrap() = replacement;
        assert!(
            Session::from_bytes(&serde_json::to_vec(&value).unwrap()).is_err(),
            "{path}"
        );
        if let Ok(session) = serde_json::from_value::<Session>(value) {
            assert!(session.to_bytes().is_err(), "{path}");
        }
    }
}

#[test]
fn rejects_invalid_json_duplicates_unknown_fields_and_trailing_data() {
    let sample = std::str::from_utf8(SAMPLE).unwrap();
    for malformed in [
        String::new(),
        "{}".into(),
        format!("{sample} null"),
        sample.replacen('{', r#"{"version":1,"#, 1),
        sample.replacen('{', r#"{"headers":[],"#, 1),
        sample.replace("\"kind\"", "\"kind\":\"click\",\"kind\""),
        "[".repeat(16_000),
    ] {
        assert!(Session::from_bytes(malformed.as_bytes()).is_err());
    }
    assert!(Session::from_bytes(&[0xff, 0]).is_err());
    assert!(Session::from_bytes(&vec![b' '; MAX_BYTES + 1]).is_err());
}

#[test]
fn objects_cannot_be_encoded_as_positional_arrays() {
    let cases = [
        ("/viewport", json!([390, 844])),
        ("/events/0", json!([0, {"kind":"click","target":null}])),
        ("/events/0/event", json!(["click", null])),
        ("/events/0/event/target", json!(["button", "id", "submit"])),
        ("/events/2/event/link", json!([1, "dispatch"])),
    ];
    let raw = br#"[1,"http://localhost","/",{"width":390,"height":844},"webkit",[]]"#;
    assert!(Session::from_bytes(raw).is_err());
    for (path, replacement) in cases {
        let mut value: Value = serde_json::from_slice(SAMPLE).unwrap();
        *value.pointer_mut(path).unwrap() = replacement;
        assert!(
            Session::from_bytes(&serde_json::to_vec(&value).unwrap()).is_err(),
            "{path}"
        );
    }
}

#[test]
fn event_and_file_limits_are_consistent() {
    let mut session = Session::from_bytes(SAMPLE).unwrap();
    session.events = vec![
        Entry {
            at_ms: MAX_DURATION_MS,
            event: Event::Failure {
                source: Source::Xhr,
                status: 0,
                path: Some("/abcd".repeat(102)),
                link: None,
            }
        };
        MAX_EVENTS
    ];
    let bytes = session.to_bytes().unwrap();
    assert!(bytes.len() < MAX_BYTES);
    assert_eq!(Session::from_bytes(&bytes).unwrap(), session);
    session.events.push(session.events[0].clone());
    assert!(session.to_bytes().is_err());
    assert!(Session::from_bytes(&serde_json::to_vec(&session).unwrap()).is_err());
}
