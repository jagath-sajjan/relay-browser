use std::sync::Arc;

use relay::{
    address,
    recording::Failure,
    replay::{Action, Phase, Replay},
    session::{Entry, Event, Evidence, Navigation, Session, Source},
};
use url::Url;

fn sample() -> Session {
    Session::from_bytes(include_bytes!("../fixtures/express.relay")).unwrap()
}

fn begin(session: Session) -> (Replay, Url) {
    let mut replay = Replay::new(Arc::new(session), "4175").unwrap();
    let url = replay.initial_url().unwrap();
    assert_eq!(url.as_str(), "http://127.0.0.1:4175/");
    assert!(replay.step(&url, replay.viewport()).is_err());
    replay.arrive(&url, replay.viewport());
    assert_eq!(replay.progress().phase, Phase::Ready);
    (replay, url)
}

fn failure(serial: u32, evidence: Evidence) -> Failure {
    Failure {
        source: Source::Fetch,
        status: 503,
        path: Some("/api/rates/express".into()),
        serial: Some(serial),
        evidence: Some(evidence),
    }
}

fn click(r: &mut Replay, url: &Url, expected: usize) {
    let action = r.step(url, r.viewport()).unwrap();
    assert!(matches!(action, Some(Action::Click {number, ..}) if number == expected));
    assert!(r.step(url, r.viewport()).is_err());
    r.clicked(expected, Ok(()));
}

#[test]
fn manual_replay_pauses_and_checks_the_actual_request() {
    let (mut r, url) = begin(sample());
    click(&mut r, &url, 1);
    r.toggle_pause().unwrap();
    assert!(r.step(&url, r.viewport()).is_err());
    assert_eq!(r.progress().completed, 1);
    r.toggle_pause().unwrap();
    click(&mut r, &url, 2);
    r.observe(failure(1, Evidence::Dispatch));
    r.observe(failure(2, Evidence::Recent));
    assert!(r.step(&url, r.viewport()).unwrap().is_none());
    assert_eq!(r.progress().phase, Phase::Checking);
    let mut wrong = failure(2, Evidence::Dispatch);
    wrong.path = Some("/other".into());
    r.observe(wrong);
    assert_eq!(r.progress().phase, Phase::Checking);
    r.observe(failure(2, Evidence::Dispatch));
    assert_eq!(r.progress().phase, Phase::Complete);
    assert_eq!(r.progress().completed, 3);
    assert!(r.step(&url, r.viewport()).is_err());
}

#[test]
fn a_fast_response_before_click_confirmation_is_consumed_only_once() {
    let mut session = sample();
    session.events.push(session.events[2].clone());
    let (mut r, url) = begin(session);
    click(&mut r, &url, 1);
    r.step(&url, r.viewport()).unwrap();
    r.observe(failure(2, Evidence::Dispatch));
    r.clicked(1, Ok(()));
    assert_eq!(r.progress().phase, Phase::Clicking);
    r.clicked(2, Ok(()));
    r.step(&url, r.viewport()).unwrap();
    assert_eq!(r.progress().completed, 3);
    r.step(&url, r.viewport()).unwrap();
    assert_eq!(r.progress().phase, Phase::Checking);
    r.fail("Timed out");
    r.observe(failure(2, Evidence::Dispatch));
    assert_eq!(r.progress().error, Some("Timed out"));
}

#[test]
fn invalid_origin_size_and_targets_fail_closed() {
    assert!(Replay::new(sample().into(), "http://example.com").is_err());
    let (mut r, _) = begin(sample());
    r.step(&address::open("localhost:4174").unwrap(), r.viewport())
        .unwrap();
    assert_eq!(r.progress().phase, Phase::Failed);
    let (mut r, url) = begin(sample());
    let mut size = r.viewport();
    size.width -= 1;
    assert!(r.step(&url, size).unwrap().is_none());
    assert_eq!(r.progress().phase, Phase::Failed);
    let mut session = sample();
    session.events[0].event = Event::Click { target: None };
    let (mut r, url) = begin(session);
    assert!(r.step(&url, r.viewport()).unwrap().is_none());
    assert_eq!(r.progress().phase, Phase::Failed);
    let (mut r, url) = begin(sample());
    r.step(&url, r.viewport()).unwrap();
    r.clicked(1, Err("Ambiguous target"));
    assert_eq!(r.progress().error, Some("Ambiguous target"));
    assert_eq!(r.progress().completed, 0);
}

fn navigation(via: Navigation, page: &str) -> Entry {
    Entry {
        at_ms: 9999,
        event: Event::Navigate {
            via,
            page: page.into(),
        },
    }
}

#[test]
fn observe_transitions_without_repeating_navigation() {
    let mut session = sample();
    session.events.truncate(1);
    session.events.extend([
        navigation(Navigation::Observed, "/two"),
        navigation(Navigation::Back, "/"),
        navigation(Navigation::Forward, "/two"),
        navigation(Navigation::Reload, "/two"),
        navigation(Navigation::Open, "/three"),
    ]);
    let (mut r, url) = begin(session);
    let two = url.join("/two").unwrap();
    click(&mut r, &url, 1);
    r.arrive(&two, r.viewport());
    assert!(r.step(&two, r.viewport()).unwrap().is_none());
    let mut current = two;
    for via in [
        Navigation::Back,
        Navigation::Forward,
        Navigation::Reload,
        Navigation::Open,
    ] {
        let Some(Action::Navigate {
            via: method,
            url: next,
        }) = r.step(&current, r.viewport()).unwrap()
        else {
            panic!("Expected navigation")
        };
        assert_eq!(method, via);
        r.arrive(&next, r.viewport());
        current = next;
    }
    assert_eq!(current.path(), "/three");
    assert_eq!(r.progress().phase, Phase::Complete);
}

#[test]
fn never_traverse_history_from_before_replay() {
    let mut session = sample();
    session.events = vec![navigation(Navigation::Back, "/")];
    let (mut r, url) = begin(session);
    assert!(r.step(&url, r.viewport()).unwrap().is_none());
    assert_eq!(r.progress().phase, Phase::Failed);
}
