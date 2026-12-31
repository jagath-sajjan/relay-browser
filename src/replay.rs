use std::{collections::VecDeque, sync::Arc};

use serde::Serialize;
use url::Url;

use crate::{
    address, privacy,
    recording::Failure,
    session::{Event, Evidence, MAX_EVENTS, Navigation, Session, Target},
    viewport::Size,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Opening,
    Ready,
    Paused,
    Clicking,
    Navigating,
    Checking,
    Complete,
    Failed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Click {
        target: Target,
        page: String,
        number: usize,
    },
    Navigate {
        via: Navigation,
        url: Url,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub phase: Phase,
    pub completed: usize,
    pub total: usize,
    pub error: Option<&'static str>,
}

pub struct Replay {
    session: Arc<Session>,
    origin: String,
    progress: Progress,
    history: Vec<String>,
    position: usize,
    transitions: VecDeque<String>,
    failures: VecDeque<Failure>,
}

impl Replay {
    pub fn new(session: Arc<Session>, destination: &str) -> Result<Self, &'static str> {
        session.validate()?;
        let origin = address::destination(destination, &session.origin)?;
        Ok(Self {
            origin,
            progress: Progress {
                phase: Phase::Opening,
                completed: 0,
                total: session.events.len(),
                error: None,
            },
            history: vec![session.initial_page.clone()],
            position: 0,
            session,
            transitions: VecDeque::new(),
            failures: VecDeque::new(),
        })
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn initial_url(&self) -> Result<Url, &'static str> {
        address::parse(&format!("{}{}", self.origin, self.session.initial_page))
    }

    pub fn viewport(&self) -> Size {
        self.session.viewport
    }

    pub fn progress(&self) -> Progress {
        self.progress
    }

    pub fn fail(&mut self, reason: &'static str) {
        if !matches!(self.progress.phase, Phase::Complete | Phase::Failed) {
            self.progress.phase = Phase::Failed;
            self.progress.error = Some(reason);
        }
    }

    fn ready(&mut self) {
        self.progress.phase = if self.progress.completed == self.progress.total {
            Phase::Complete
        } else {
            Phase::Ready
        };
    }

    fn advance(&mut self) {
        self.progress.completed += 1;
        self.ready();
    }

    pub fn toggle_pause(&mut self) -> Result<(), &'static str> {
        self.progress.phase = match self.progress.phase {
            Phase::Ready => Phase::Paused,
            Phase::Paused => Phase::Ready,
            _ => return Err("Pause between steps"),
        };
        Ok(())
    }

    pub fn arrive(&mut self, url: &Url, size: Size) {
        if matches!(self.progress.phase, Phase::Complete | Phase::Failed) {
            return;
        }
        if address::origin(url) != self.origin || !privacy::portable_path(url.path()) {
            self.fail("Page left the approved destination");
        } else if size != self.viewport() {
            self.fail("Content size differs from the session");
        } else if self.progress.phase == Phase::Opening {
            if self.session.initial_page == url.path() {
                self.ready();
            } else {
                self.fail("Initial page differs from the session");
            }
        } else if self.transitions.len() >= MAX_EVENTS {
            self.fail("Too many page changes");
        } else {
            self.transitions.push_back(url.path().to_owned());
            self.check_navigation();
        }
    }

    pub fn observe(&mut self, mut failure: Failure) {
        if !failure.is_failure() || matches!(self.progress.phase, Phase::Complete | Phase::Failed) {
            return;
        }
        if self.failures.len() >= MAX_EVENTS {
            self.fail("Too many network failures");
            return;
        }
        failure.path = failure.path.filter(|p| privacy::portable_path(p));
        self.failures.push_back(failure);
        self.check_failure();
    }

    fn check_failure(&mut self) {
        if self.progress.phase != Phase::Checking {
            return;
        }
        let Event::Failure {
            source,
            status,
            path,
            link,
        } = &self.session.events[self.progress.completed].event
        else {
            return;
        };
        let hit = self.failures.iter().position(|f| {
            f.status == *status
                && f.source == *source
                && f.path == *path
                && link.is_none_or(|l| {
                    f.serial == Some(l.click as u32)
                        && (l.evidence == Evidence::Recent
                            || f.evidence == Some(Evidence::Dispatch))
                })
        });
        if let Some(index) = hit {
            self.failures.remove(index);
            self.advance();
        }
    }

    fn check_navigation(&mut self) {
        if self.progress.phase != Phase::Navigating {
            return;
        }
        let Some(actual) = self.transitions.pop_front() else {
            return;
        };
        let Event::Navigate { page, via } = &self.session.events[self.progress.completed].event
        else {
            return;
        };
        if *page != actual {
            self.fail("Unexpected navigation path");
            return;
        }
        match via {
            Navigation::Back => self.position -= 1,
            Navigation::Forward => self.position += 1,
            Navigation::Reload => {}
            Navigation::Open | Navigation::Observed => {
                self.position += 1;
                self.history.truncate(self.position);
                self.history.push(actual);
            }
        }
        self.advance();
    }

    pub fn clicked(&mut self, number: usize, result: Result<(), &'static str>) {
        if self.progress.phase == Phase::Clicking && self.progress.completed + 1 == number {
            match result {
                Ok(()) => self.advance(),
                Err(reason) => self.fail(reason),
            }
        }
    }

    pub fn step(&mut self, actual: &Url, size: Size) -> Result<Option<Action>, &'static str> {
        if self.progress.phase != Phase::Ready {
            return Err("Replay is not ready for a step");
        }
        if address::origin(actual) != self.origin {
            self.fail("Unexpected page origin");
            return Ok(None);
        }
        if self.viewport() != size {
            self.fail("Content size differs from the session");
            return Ok(None);
        }
        let expected = &self.history[self.position];
        let event = &self.session.events[self.progress.completed].event;
        let observing = matches!(
            event,
            Event::Navigate {
                via: Navigation::Observed,
                ..
            } | Event::Failure { .. }
        );
        if !observing && (!self.transitions.is_empty() || expected != actual.path()) {
            self.fail("Page changed before this step");
            return Ok(None);
        }
        match event {
            Event::Click { target: None } => self.fail("No unique target was recorded"),
            Event::Click {
                target: Some(target),
            } => {
                self.progress.phase = Phase::Clicking;
                return Ok(Some(Action::Click {
                    target: target.clone(),
                    page: expected.clone(),
                    number: self.progress.completed + 1,
                }));
            }
            Event::Navigate {
                via: Navigation::Observed,
                ..
            } => {
                self.progress.phase = Phase::Navigating;
                self.check_navigation();
            }
            Event::Navigate { page, via } => {
                let valid = match via {
                    Navigation::Back => {
                        self.position > 0 && self.history[self.position - 1] == *page
                    }
                    Navigation::Forward => self.history.get(self.position + 1) == Some(page),
                    Navigation::Reload => expected == page,
                    _ => true,
                };
                if !valid {
                    self.fail("Recorded history is unavailable");
                    return Ok(None);
                }
                let url = address::parse(&format!("{}{page}", self.origin))?;
                self.progress.phase = Phase::Navigating;
                return Ok(Some(Action::Navigate { via: *via, url }));
            }
            Event::Failure { .. } => {
                self.progress.phase = Phase::Checking;
                self.check_failure();
            }
        }
        Ok(None)
    }
}
