use std::{collections::VecDeque, time::Instant};

use serde::Deserialize;
use url::Url;

use crate::{
    address, privacy,
    session::{
        Engine, Entry, Event, Evidence, Link, MAX_DURATION_MS, MAX_EVENTS, Navigation, Session,
        Source, Target, VERSION, failure_status,
    },
    viewport::Size,
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Failure {
    pub source: Source,
    pub status: u16,
    pub path: Option<String>,
    pub serial: Option<u32>,
    pub evidence: Option<Evidence>,
}

impl Failure {
    pub fn is_failure(&self) -> bool {
        failure_status(self.status)
    }
}

pub struct Recording {
    pub session: Session,
    started: Instant,
    clicks: VecDeque<(u32, usize)>,
}

impl Recording {
    pub fn start(url: &Url, viewport: Size, engine: Engine) -> Result<Self, &'static str> {
        address::parse(url.as_str())?;
        Ok(Self {
            session: Session {
                version: VERSION,
                origin: address::origin(url),
                initial_page: privacy::page(url)?,
                viewport: viewport.validate()?,
                engine,
                events: Vec::new(),
            },
            started: Instant::now(),
            clicks: VecDeque::new(),
        })
    }

    pub fn new_document(&mut self) {
        self.clicks.clear();
    }

    pub fn click(&mut self, serial: u32, target: Option<Target>) -> Result<(), &'static str> {
        if serial == 0 || self.clicks.back().is_some_and(|(id, _)| *id >= serial) {
            return Err("Invalid page event order");
        }
        self.push(Event::Click {
            target: target.filter(Target::is_valid),
        })?;
        if self.clicks.len() == 64 {
            self.clicks.pop_front();
        }
        self.clicks.push_back((serial, self.session.events.len()));
        Ok(())
    }

    pub fn navigate(&mut self, url: &Url, via: Navigation) -> Result<(), &'static str> {
        if address::origin(url) != self.session.origin {
            return Err("Recording requires one origin");
        }
        self.push(Event::Navigate {
            page: privacy::page(url)?,
            via,
        })
    }

    pub fn failure(&mut self, failure: Failure) -> Result<(), &'static str> {
        if !failure.is_failure() {
            return Err("Invalid failure status");
        }
        let link = failure
            .serial
            .zip(failure.evidence)
            .and_then(|(serial, evidence)| {
                self.clicks
                    .iter()
                    .rev()
                    .find(|(id, _)| *id == serial)
                    .map(|(_, click)| Link {
                        click: *click,
                        evidence,
                    })
            });
        self.push(Event::Failure {
            source: failure.source,
            status: failure.status,
            path: failure.path.filter(|path| privacy::portable_path(path)),
            link,
        })
    }

    fn push(&mut self, event: Event) -> Result<(), &'static str> {
        let elapsed = self.started.elapsed().as_millis();
        if self.session.events.len() >= MAX_EVENTS || elapsed > u128::from(MAX_DURATION_MS) {
            return Err("Recording limit reached");
        }
        self.session.events.push(Entry {
            at_ms: elapsed as u32,
            event,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{session::Attribute, viewport::PRESETS};

    fn start() -> Recording {
        let url = address::open("localhost:8080/start?code=private#id").unwrap();
        Recording::start(&url, PRESETS[0].1, Engine::Webkit).unwrap()
    }

    fn failure(serial: u32, evidence: Evidence) -> Failure {
        Failure {
            source: Source::Fetch,
            status: 503,
            path: Some("/api?token=private".into()),
            serial: Some(serial),
            evidence: Some(evidence),
        }
    }

    #[test]
    fn keeps_explicit_evidence_and_original_order_on_out_of_order_responses() {
        let mut r = start();
        r.click(1, None).unwrap();
        r.click(2, None).unwrap();
        r.failure(failure(2, Evidence::Recent)).unwrap();
        r.failure(failure(1, Evidence::Dispatch)).unwrap();
        r.new_document();
        r.failure(failure(1, Evidence::Dispatch)).unwrap();
        let events = &r.session.events;
        assert!(matches!(
            events[2].event,
            Event::Failure {
                link: Some(Link {
                    click: 2,
                    evidence: Evidence::Recent
                }),
                ..
            }
        ));
        assert!(matches!(
            events[3].event,
            Event::Failure {
                link: Some(Link {
                    click: 1,
                    evidence: Evidence::Dispatch
                }),
                ..
            }
        ));
        assert!(matches!(events[4].event, Event::Failure { link: None, .. }));
        assert!(events.windows(2).all(|w| w[0].at_ms <= w[1].at_ms));
    }

    #[test]
    fn drops_unsafe_targets_and_paths_without_losing_the_action() {
        let mut r = start();
        r.click(
            1,
            Some(Target {
                tag: "button".into(),
                by: Attribute::Id,
                value: "token-private".into(),
            }),
        )
        .unwrap();
        r.failure(failure(1, Evidence::Recent)).unwrap();
        let session = r.session;
        assert_eq!(session.initial_page, "/start");
        assert!(matches!(
            session.events[0].event,
            Event::Click { target: None }
        ));
        assert!(matches!(
            session.events[1].event,
            Event::Failure { path: None, .. }
        ));
        assert!(!serde_json::to_string(&session).unwrap().contains("private"));
    }

    #[test]
    fn rejects_cross_origin_and_enforces_capacity() {
        let mut r = start();
        assert!(
            r.navigate(&address::open("localhost:8079").unwrap(), Navigation::Open)
                .is_err()
        );
        for n in 1..=MAX_EVENTS {
            r.click(n as u32, None).unwrap();
        }
        assert!(r.click(2000, None).is_err());
        assert_eq!(r.session.events.len(), MAX_EVENTS);
        assert_eq!(r.clicks.len(), 64);
    }
}
