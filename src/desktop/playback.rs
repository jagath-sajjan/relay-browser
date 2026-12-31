use std::time::{Duration, Instant};

use relay::{
    address,
    recording::Failure,
    replay::{Action, Phase, Progress, Replay},
    session::Navigation,
    viewport::Size,
};
use serde_json::json;
use url::Url;

use super::{App, Message, Result};

pub struct Player {
    run: Replay,
    id: u32,
    shown: Option<Progress>,
    waiting_for_size: bool,
    pub deadline: Option<Instant>,
}

impl Player {
    pub fn opening(&self) -> bool {
        self.run.progress().phase == Phase::Opening
    }
}

fn click_result(value: &str) -> std::result::Result<(), &'static str> {
    match value {
        r#""ok""# => Ok(()),
        r#""missing""# => Err("Target not found"),
        r#""multiple""# => Err("More than one target matched"),
        r#""disabled""# => Err("Target is disabled"),
        r#""hidden""# => Err("Target is hidden"),
        r#""obscured""# => Err("Another element covers the target"),
        r#""private""# => Err("Private target blocked"),
        r#""changed""# => Err("Target changed"),
        r#""page""# => Err("Page changed before this step"),
        r#""size""# => Err("Content size differs from the session"),
        _ => Err("Could not confirm the click"),
    }
}

impl App {
    pub(super) fn start_replay(&mut self, run: Replay) -> Result<()> {
        let url = run.initial_url()?;
        self.fixed = Some(run.viewport());
        self.ensure_page()?;
        self.policy.restrict(Some(run.origin().to_owned()));
        self.size = None;
        self.epoch = self.epoch.wrapping_add(1);
        self.player = Some(Player {
            run,
            id: self.epoch,
            shown: None,
            waiting_for_size: false,
            deadline: None,
        });
        self.show_progress()?;
        self.layout()?;
        if self.navigate(Navigation::Open, Some(&url)).is_err() {
            self.fail_replay("Cannot load the initial page")?;
        }
        Ok(())
    }

    pub(super) fn show_progress(&mut self) -> Result<()> {
        let Some(player) = &mut self.player else {
            return Ok(());
        };
        let state = player.run.progress();
        if player.shown == Some(state) {
            return Ok(());
        }
        player.shown = Some(state);
        let wait = match state.phase {
            Phase::Opening | Phase::Navigating => Some(12),
            Phase::Clicking | Phase::Checking => Some(5),
            _ => None,
        };
        player.deadline = wait.map(|seconds| Instant::now() + Duration::from_secs(seconds));
        self.send(json!({"progress":state}))
    }

    pub(super) fn fail_replay(&mut self, reason: &'static str) -> Result<()> {
        if let Some(player) = &mut self.player {
            player.run.fail(reason);
            self.show_progress()?;
        }
        Ok(())
    }

    pub(super) fn replay_timeout(&mut self) -> Result<()> {
        if let Some(player) = &self.player
            && player.deadline.is_some_and(|end| Instant::now() >= end)
        {
            let reason = match player.run.progress().phase {
                Phase::Opening if player.waiting_for_size => {
                    "Content size differs from the session"
                }
                Phase::Opening => "Initial page did not load",
                Phase::Navigating => "Expected navigation did not occur",
                Phase::Clicking => "Click was not confirmed in time",
                _ => "Matching network failure not observed",
            };
            self.fail_replay(reason)?;
        }
        Ok(())
    }

    pub(super) fn pause(&mut self) -> Result<()> {
        let player = self.player.as_mut().ok_or("Start replay first")?;
        player.run.toggle_pause()?;
        self.show_progress()
    }

    pub(super) fn step(&mut self) -> Result<()> {
        if self.loading.is_some() || self.committing {
            return Err("Wait for the page to load".into());
        }
        let url = address::parse(&self.page()?.url()?)?;
        let player = self.player.as_mut().ok_or("Start replay first")?;
        let size = self.size.ok_or("Wait for the viewport")?;
        let action = player.run.step(&url, size)?;
        let id = player.id;
        self.show_progress()?;
        match action {
            Some(Action::Click {
                target,
                page,
                number,
            }) => {
                let args = json!({
                    "origin":address::origin(&url), "viewport":size, "page":page,
                    "target":target, "number":number, "epoch":self.epoch
                });
                let sender = self.sender.clone();
                let result = self.page()?.evaluate_script_with_callback(
                    &format!("window.__relay?.run({args})"),
                    move |value| {
                        sender.post(Message::Clicked {
                            id,
                            number,
                            result: click_result(&value),
                        })
                    },
                );
                if result.is_err() {
                    self.fail_replay("Could not send the click")?;
                }
            }
            Some(Action::Navigate { via, url }) => match self.navigate(via, Some(&url)) {
                Ok(()) => {}
                Err(_) => self.fail_replay("Requested navigation unavailable")?,
            },
            None => {}
        }
        Ok(())
    }

    pub(super) fn clicked(
        &mut self,
        id: u32,
        number: usize,
        result: std::result::Result<(), &'static str>,
    ) -> Result<()> {
        if let Some(player) = &mut self.player
            && player.id == id
        {
            player.run.clicked(number, result);
            self.show_progress()?;
        }
        Ok(())
    }

    pub(super) fn replay_failure(&mut self, failure: Failure) -> Result<()> {
        if let Some(player) = &mut self.player {
            player.run.observe(failure);
            self.show_progress()?;
        }
        Ok(())
    }

    pub(super) fn replay_arrival(&mut self, url: &Url, size: Size) -> Result<()> {
        if let Some(player) = &mut self.player {
            // GTK may finish navigation before allocating the new view at its final size.
            if player.opening() && player.run.viewport() != size {
                player.waiting_for_size = true;
                player.deadline = Some(Instant::now() + Duration::from_secs(3));
                self.report("Waiting for the recorded viewport", false);
                return Ok(());
            }
            player.waiting_for_size = false;
            player.run.arrive(url, size);
            self.show_progress()?;
        }
        Ok(())
    }

    pub(super) fn replay_size(&mut self, size: Size) -> Result<()> {
        if let Some(player) = &mut self.player
            && player.waiting_for_size
            && player.opening()
            && player.run.viewport() == size
            && let Some(url) = &self.current
        {
            player.waiting_for_size = false;
            player.run.arrive(url, size);
            self.show_progress()?;
        }
        Ok(())
    }
}
