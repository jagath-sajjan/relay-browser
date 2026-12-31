use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use relay::{
    address,
    replay::Replay,
    session::{MAX_BYTES, Session},
};
use serde_json::json;
use tempfile::NamedTempFile;

use super::{App, Message, Result, Tape, platform};

#[derive(Default)]
pub enum Files {
    #[default]
    Idle,
    Busy,
    Review(Review),
}

pub enum Review {
    Save,
    Import(Session),
    Replay(Option<String>),
}

impl Files {
    pub fn busy(&self) -> bool {
        matches!(self, Self::Busy)
    }

    pub fn reviewing(&self) -> bool {
        matches!(self, Self::Review(_))
    }
}

pub enum Completed {
    Loaded(Session),
    Saved,
}

fn check_extension(path: &Path) -> io::Result<()> {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("relay"))
    {
        Ok(())
    } else {
        Err(io::Error::other("Choose a .relay file"))
    }
}

fn read_session(path: &Path) -> io::Result<Session> {
    check_extension(path)?;
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() {
        return Err(io::Error::other("Choose a regular session file"));
    }
    if meta.len() > MAX_BYTES as u64 {
        return Err(io::Error::other("Session exceeds 1 MiB"));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    File::open(path)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    Session::from_bytes(&bytes).map_err(io::Error::other)
}

fn write_session(mut path: PathBuf, session: &Session) -> io::Result<()> {
    let append = path.extension().is_none();
    if append {
        path.set_extension("relay");
    }
    check_extension(&path)?;
    if fs::symlink_metadata(&path).is_ok_and(|meta| !meta.is_file()) {
        return Err(io::Error::other("Choose a regular session file"));
    }
    let bytes = session.to_bytes().map_err(io::Error::other)?;
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing folder"))?;
    let mut temp = NamedTempFile::new_in(parent)?;
    temp.write_all(&bytes)?;
    temp.as_file().sync_all()?;
    // Native overwrite approval only applies to the exact name chosen in the dialog.
    if append {
        temp.persist_noclobber(path)?;
    } else {
        temp.persist(path)?;
    }
    Ok(())
}

impl App {
    fn file_task(
        &mut self,
        operation: impl FnOnce() -> io::Result<Completed> + Send + 'static,
    ) -> Result<()> {
        let sender = self.sender.clone();
        std::thread::Builder::new()
            .name("session".into())
            .spawn(move || sender.complete(Message::File(operation())))?;
        self.files = Files::Busy;
        self.report("Processing session", false);
        Ok(())
    }

    pub(super) fn import(&mut self, path: Option<PathBuf>) -> Result<()> {
        if self.tape.recording() {
            return Err("Stop recording to import".into());
        }
        if let Some(path) = path.or_else(|| platform::choose_file(&self.window, false)) {
            self.file_task(move || read_session(&path).map(Completed::Loaded))?;
        }
        Ok(())
    }

    pub(super) fn file_result(&mut self, result: io::Result<Completed>) -> Result<()> {
        self.files = Files::Idle;
        match result? {
            Completed::Loaded(session) => self.review(Review::Import(session)),
            Completed::Saved => {
                if let Tape::Ready { dirty, .. } = &mut self.tape {
                    *dirty = false;
                }
                self.report("Session saved", false);
                Ok(())
            }
        }
    }

    pub(super) fn review(&mut self, review: Review) -> Result<()> {
        let mut destination = None;
        let (purpose, session) = match &review {
            Review::Import(session) => ("import", session),
            Review::Save => ("save", self.tape.session()?.as_ref()),
            Review::Replay(input) => {
                if self.loading.is_some() {
                    return Err("Wait for the page to load".into());
                }
                let session = self.tape.session()?.as_ref();
                destination = Some(address::destination(
                    input.as_deref().unwrap_or(&session.origin),
                    &session.origin,
                )?);
                ("replay", session)
            }
        };
        session.validate()?;
        self.chrome.focus()?;
        self.send(json!({"preview":{
            "purpose":purpose, "session":session, "engine":Self::engine(),
            "destination": destination, "current": self.current.as_ref().map(address::origin)
        }}))?;
        self.show_page(false)?;
        self.files = Files::Review(review);
        Ok(())
    }

    fn close_review(&mut self) -> Result<()> {
        self.send(json!({"closePreview":true}))?;
        self.files = Files::Idle;
        if self.current.is_some() {
            self.show_page(true)?;
        }
        Ok(())
    }

    pub(super) fn cancel_review(&mut self) -> Result<()> {
        if self.files.reviewing() {
            self.close_review()?;
            self.report("Cancelled", false);
        }
        Ok(())
    }

    pub(super) fn accept(&mut self, destination: Option<String>) -> Result<()> {
        match &self.files {
            Files::Review(Review::Replay(_)) => {
                let session = self.tape.session()?.clone();
                let destination = destination.as_deref().unwrap_or_default();
                let run = match Replay::new(session, destination) {
                    Ok(run) => run,
                    Err(reason) => return self.send(json!({"reviewError":reason})),
                };
                if destination.trim_end_matches('/') != run.origin() {
                    return self.send(json!({"reviewOrigin":run.origin()}));
                }
                self.close_review()?;
                self.start_replay(run)?;
            }
            Files::Review(Review::Import(_)) => {
                if !self.can_discard() {
                    return Ok(());
                }
                let Files::Review(Review::Import(session)) = std::mem::take(&mut self.files) else {
                    return Err("No import to review".into());
                };
                self.close_review()?;
                self.send(json!({"reset":true, "entries":session.events, "panel":"events", "recording":false}))?;
                self.tape = Tape::Ready {
                    session: session.into(),
                    dirty: false,
                };
                self.report("Session imported", false);
            }
            Files::Review(Review::Save) => {
                let Some(path) = platform::choose_file(&self.window, true) else {
                    return Ok(());
                };
                let session = self.tape.session()?.clone();
                self.close_review()?;
                self.file_task(move || write_session(path, &session).map(|()| Completed::Saved))?;
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_is_bounded_and_appended_names_cannot_clobber_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.relay");
        let sample = Session::from_bytes(include_bytes!("../../fixtures/express.relay")).unwrap();
        write_session(path.clone(), &sample).unwrap();
        assert_eq!(read_session(&path).unwrap(), sample);
        assert!(write_session(dir.path().join("sample"), &sample).is_err());
        assert!(write_session(dir.path().join("sample.txt"), &sample).is_err());
        let mut invalid = sample.clone();
        invalid.version = 0;
        assert!(write_session(path.clone(), &invalid).is_err());
        assert_eq!(read_session(&path).unwrap(), sample);
        File::create(&path)
            .unwrap()
            .set_len(MAX_BYTES as u64 + 1)
            .unwrap();
        assert!(read_session(&path).is_err());
    }
}
