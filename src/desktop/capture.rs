use std::sync::Arc;

use relay::{
    address,
    recording::Recording,
    session::{Engine, Navigation, Session},
    viewport::Size,
};
use serde_json::json;
use url::Url;

use super::{App, Message, Result, platform};

#[derive(Default)]
pub enum Tape {
    #[default]
    Empty,
    Recording(Recording),
    Ready {
        session: Arc<Session>,
        dirty: bool,
    },
}

impl Tape {
    pub fn session(&self) -> Result<&Arc<Session>> {
        match self {
            Self::Recording(_) => Err("Stop recording first".into()),
            Self::Ready { session, .. } => Ok(session),
            Self::Empty => Err("Record or import a session first".into()),
        }
    }

    pub fn recording(&self) -> bool {
        matches!(self, Self::Recording(_))
    }

    pub fn dirty(&self) -> bool {
        match self {
            Self::Empty => false,
            Self::Recording(recording) => !recording.session.events.is_empty(),
            Self::Ready { session, dirty } => *dirty && !session.events.is_empty(),
        }
    }
}

impl App {
    pub(super) fn engine() -> Engine {
        if cfg!(windows) {
            Engine::Webview2
        } else {
            Engine::Webkit
        }
    }

    pub(super) fn can_discard(&self) -> bool {
        if self.files.busy() {
            self.report("Wait for the session file", true);
            return false;
        }
        !self.tape.dirty() || platform::discard(&self.window)
    }

    pub(super) fn record(&mut self) -> Result<()> {
        if self.tape.recording() {
            return Err("Already recording".into());
        }
        let url = self.current.as_ref().ok_or("Open a local app first")?;
        if self.loading.is_some() || self.size.is_none() {
            return Err("Wait for the page to load".into());
        }
        let area = self.area.ok_or("Wait for the viewport")?;
        let size = self.fixed.unwrap_or(Size {
            width: area.width,
            height: area.height,
        });
        if self.fixed.is_some() && self.size != Some(size) {
            return Err("Enlarge the window to fit the exact size".into());
        }
        let recording = Recording::start(url, size, Self::engine())?;
        if !self.can_discard() {
            return Ok(());
        }
        self.fixed = Some(size);
        self.layout()?;
        self.policy.restrict(Some(recording.session.origin.clone()));
        self.pending_nav = None;
        self.tape = Tape::Recording(recording);
        self.observe()?;
        self.send(json!({"recording":true,"reset":true,"panel":"events"}))?;
        self.report("Recording", false);
        self.page()?.focus()?;
        Ok(())
    }

    pub(super) fn stop(&mut self) -> Result<()> {
        if self.player.take().is_some() {
            self.policy.restrict(None);
            self.observe()?;
            self.send(json!({"progress":null}))?;
            self.state()?;
            self.report("Replay stopped", false);
            return Ok(());
        }
        if !self.tape.recording() {
            return Err("Nothing to stop".into());
        }
        if let Tape::Recording(recording) = std::mem::take(&mut self.tape) {
            self.tape = Tape::Ready {
                session: Arc::new(recording.session),
                dirty: true,
            };
        }
        self.policy.restrict(None);
        self.pending_nav = None;
        self.observe()?;
        self.send(json!({"recording":false}))?;
        self.report("Recording stopped", false);
        Ok(())
    }

    pub(super) fn observe(&mut self) -> Result<()> {
        self.epoch = self.epoch.wrapping_add(1);
        let epoch = self.epoch;
        let mode = if self.tape.recording() {
            "record"
        } else if self.player.is_some() {
            "replay"
        } else {
            self.page()?
                .evaluate_script("window.__relay?.observe(null, 0)")?;
            return Ok(());
        };
        let url = self.current.clone().ok_or("Page unavailable")?;
        let sender = self.sender.clone();
        self.page()?.evaluate_script_with_callback(
            &format!("window.__relay?.observe({}, {epoch})", json!(mode)),
            move |reply| {
                let size = serde_json::from_str(&reply).ok();
                sender.post(Message::Attached {
                    epoch,
                    url: url.clone(),
                    size,
                });
            },
        )?;
        Ok(())
    }

    pub(super) fn capture(
        &mut self,
        add: impl FnOnce(&mut Recording) -> std::result::Result<(), &'static str>,
    ) -> Result<()> {
        let Tape::Recording(recording) = &mut self.tape else {
            return Ok(());
        };
        if let Err(reason) = add(recording) {
            self.stop()?;
            return Err(format!("Recording stopped. {reason}").into());
        }
        let entry = recording.session.events.last().ok_or("Missing event")?;
        let update = json!({"append":entry});
        self.send(update)
    }

    pub(super) fn location(&mut self, url: Url, document: bool) -> Result<()> {
        if !self.policy.permits(&url) {
            self.show_page(false)?;
            self.fail_replay("Page left the approved origin")?;
            return Err("Page left the approved origin".into());
        }
        let changed = self.current.as_ref() != Some(&url);
        if self.tape.recording() && (changed || (document && self.pending_nav.is_some())) {
            let via = self.pending_nav.take().unwrap_or(Navigation::Observed);
            self.capture(|recording| recording.navigate(&url, via))?;
        }
        self.current = Some(url);
        if document {
            if let Tape::Recording(recording) = &mut self.tape {
                recording.new_document();
            }
            if self.tape.recording() || self.player.is_some() {
                self.observe()?;
            }
        }
        Ok(())
    }

    pub(super) fn navigate(&mut self, via: Navigation, url: Option<&Url>) -> Result<()> {
        if let Some(url) = url
            && !self.policy.permits(url)
        {
            return Err("Stop the session to change origin".into());
        }
        if via == Navigation::Open {
            self.ensure_page()?;
        }
        let page = self.page()?;
        match via {
            Navigation::Open => page.load_url(url.ok_or("Missing local address")?.as_str())?,
            Navigation::Back if page.can_go_back()? => page.go_back()?,
            Navigation::Forward if page.can_go_forward()? => page.go_forward()?,
            Navigation::Reload if self.current.is_some() => page.reload()?,
            _ => return Err("Navigation unavailable".into()),
        }
        if self.tape.recording() {
            self.pending_nav = Some(via);
        }
        self.begin_loading();
        Ok(())
    }

    pub(super) fn current_location(&mut self) -> Result<()> {
        if let Ok(url) = address::parse(&self.page()?.url()?)
            && self.current.as_ref() != Some(&url)
            && !self.committing
            && !self.player.as_ref().is_some_and(|p| p.opening())
        {
            self.location(url.clone(), false)?;
            if let Some(size) = self.size {
                self.replay_arrival(&url, size)?;
            }
            if self.loading.take().is_some() && self.player.is_none() {
                self.report(
                    if self.tape.recording() {
                        "Recording"
                    } else {
                        "Ready"
                    },
                    false,
                );
            }
            self.state()?;
        }
        Ok(())
    }
}
