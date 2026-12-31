mod capture;
mod engine;
mod files;
#[cfg(target_os = "macos")]
mod macos;
mod platform;
mod playback;

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender, TrySendError},
    },
    time::{Duration, Instant},
};

use capture::Tape;
use engine::{Guest, Policy, Ui};
use files::{Files, Review};
use playback::Player;
use relay::{
    address,
    command::{self, Command},
    session::Navigation,
    viewport::{self, Area, Size},
};
use serde_json::{Value, json};
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop, EventLoopProxy},
    window::Window,
};
use url::Url;
use wry::WebView;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub enum Startup {
    Page(Url),
    Import(PathBuf),
}

enum Message {
    Ui(Ui),
    Guest(Guest),
    Load {
        url: Url,
        finished: bool,
    },
    Blocked,
    Fixture(std::io::Result<u16>),
    File(std::io::Result<files::Completed>),
    Attached {
        epoch: u32,
        url: Url,
        size: Option<Size>,
    },
    Clicked {
        id: u32,
        number: usize,
        result: std::result::Result<(), &'static str>,
    },
    #[cfg(target_os = "macos")]
    Shortcut(String),
}

#[derive(Clone)]
struct Sender {
    queue: SyncSender<Message>,
    wake: EventLoopProxy<()>,
    overflow: Arc<AtomicBool>,
}

impl Sender {
    fn complete(&self, message: Message) {
        if self.queue.send(message).is_ok() {
            let _ = self.wake.send_event(());
        }
    }

    fn post(&self, message: Message) {
        match self.queue.try_send(message) {
            Ok(()) => {
                let _ = self.wake.send_event(());
            }
            Err(TrySendError::Full(_)) => self.overflow.store(true, Ordering::Relaxed),
            Err(TrySendError::Disconnected(_)) => {}
        }
    }
}

struct Page {
    view: WebView,
    viewport: platform::Viewport,
}

struct App {
    chrome: WebView,
    content: Option<Page>,
    host: platform::Host,
    window: Window,
    current: Option<Url>,
    initial: Option<Startup>,
    files: Files,
    size: Option<Size>,
    fixed: Option<Size>,
    area: Option<Area>,
    ready: bool,
    loading: Option<Instant>,
    committing: bool,
    player: Option<Player>,
    quit: bool,
    tape: Tape,
    epoch: u32,
    sender: Sender,
    demo_port: Option<u16>,
    policy: Policy,
    pending_nav: Option<Navigation>,
}

pub fn run(initial: Option<Startup>) -> Result<()> {
    let events = EventLoop::new();
    let (queue, receiver) = mpsc::sync_channel(256);
    let sender = Sender {
        queue,
        wake: events.create_proxy(),
        overflow: Arc::default(),
    };
    let window = platform::window(&events)?;
    #[cfg(target_os = "macos")]
    let menu = macos::menu(sender.clone())?;
    let mut host = platform::Host::new(&window)?;
    let chrome = engine::chrome(&mut host, &window, sender.clone())?;
    let mut app = App {
        chrome,
        content: None,
        host,
        window,
        current: None,
        initial,
        files: Files::Idle,
        size: None,
        fixed: None,
        area: None,
        ready: false,
        loading: Some(Instant::now() + Duration::from_secs(15)),
        committing: false,
        player: None,
        quit: false,
        tape: Tape::Empty,
        epoch: 0,
        sender: sender.clone(),
        demo_port: None,
        policy: Policy::default(),
        pending_nav: None,
    };
    events.run(move |event, _, flow| {
        #[cfg(target_os = "macos")]
        let _menu = &menu;
        let result = match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                app.quit = app.can_discard();
                Ok(())
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. },
                ..
            } => app.resize(),
            Event::UserEvent(()) => {
                if sender.overflow.swap(false, Ordering::Relaxed) {
                    if (app.tape.recording() || app.player.is_some())
                        && let Err(error) = app.stop()
                    {
                        app.report(&error.to_string(), true);
                    }
                    app.report("Too many page events. Session interrupted", true);
                }
                receiver.try_recv().map_or(Ok(()), |msg| app.handle(msg))
            }
            _ => Ok(()),
        };
        if let Err(error) = result {
            app.report(&error.to_string(), true);
        }
        if app
            .loading
            .is_some_and(|deadline| deadline <= Instant::now())
        {
            app.loading = None;
            app.committing = false;
            app.pending_nav = None;
            if app.ready {
                app.report("Page did not load. Check the local server", true);
            } else {
                eprintln!("RELAY could not load its controls");
                *flow = ControlFlow::ExitWithCode(1);
                return;
            }
        }
        if let Err(error) = app.replay_timeout() {
            app.report(&error.to_string(), true);
        }
        *flow = if app.quit {
            ControlFlow::Exit
        } else {
            app.loading
                .into_iter()
                .chain(app.player.as_ref().and_then(|p| p.deadline))
                .min()
                .map_or(ControlFlow::Wait, ControlFlow::WaitUntil)
        };
    })
}

impl App {
    fn ensure_page(&mut self) -> Result<()> {
        if self.content.is_none() {
            let view = engine::page(
                &mut self.host,
                &self.window,
                self.sender.clone(),
                self.policy.clone(),
            )?;
            let viewport = platform::Viewport::new(&view)?;
            self.content = Some(Page { view, viewport });
            self.layout()?;
        }
        Ok(())
    }

    fn page(&self) -> Result<&WebView> {
        self.content
            .as_ref()
            .map(|p| &p.view)
            .ok_or_else(|| "Open a page first".into())
    }

    fn show_page(&self, visible: bool) -> Result<()> {
        if let Some(page) = &self.content {
            page.viewport.show(&page.view, visible)?;
        }
        Ok(())
    }

    fn resize(&self) -> Result<()> {
        let size = self
            .window
            .inner_size()
            .to_logical::<u32>(self.window.scale_factor());
        if size.width > 0 && size.height > 0 {
            self.chrome
                .set_bounds(platform::bounds(0, 0, size.width, size.height))?;
        }
        Ok(())
    }

    fn send(&self, value: Value) -> Result<()> {
        self.chrome
            .evaluate_script(&format!("window.relay({value})"))?;
        Ok(())
    }

    fn report(&self, text: &str, error: bool) {
        if !self.ready || self.send(json!({"status": text, "error": error})).is_err() {
            eprintln!("RELAY: {text}");
        }
    }

    fn state(&self) -> Result<()> {
        self.send(json!({
            "url": self.current.as_ref().map(Url::as_str),
            "canBack": self.content.is_some() && self.page()?.can_go_back()?,
            "canForward": self.content.is_some() && self.page()?.can_go_forward()?,
            "size": self.size,
        }))
    }

    fn focus(&self, target: &str) -> Result<()> {
        self.chrome.focus()?;
        self.send(json!({"focus": target}))
    }

    fn layout(&mut self) -> Result<()> {
        let Some(area) = self.area else { return Ok(()) };
        let (rect, zoom) = area.fit(self.fixed);
        let size = self.fixed.unwrap_or(Size {
            width: rect.width,
            height: rect.height,
        });
        if let Some(page) = &mut self.content {
            page.viewport.place(&page.view, rect, size, zoom)?;
        }
        self.send(json!({"frame":rect, "fixed":self.fixed, "zoom":zoom}))
    }

    fn begin_loading(&mut self) {
        self.loading = Some(Instant::now() + Duration::from_secs(12));
        self.report("Connecting", false);
    }

    fn command(&mut self, command: Command) -> Result<()> {
        if self.files.busy()
            && matches!(
                command,
                Command::Record | Command::Import | Command::Save | Command::Replay(_)
            )
        {
            return Err("Wait for the session file".into());
        }
        if self.player.is_some()
            && !matches!(
                command,
                Command::Step
                    | Command::Stop
                    | Command::Pause
                    | Command::Events
                    | Command::Help
                    | Command::Inspect
            )
        {
            return Err("Stop replay first".into());
        }
        match command {
            Command::Address => self.focus("address"),
            Command::Open(url) => self.navigate(Navigation::Open, Some(&url)),
            Command::Record => self.record(),
            Command::Stop => self.stop(),
            Command::Replay(destination) => self.review(Review::Replay(destination)),
            Command::Step => self.step(),
            Command::Pause => self.pause(),
            Command::Inspect => {
                if self.current.is_none() {
                    return Err("Open a page first".into());
                }
                self.page()?.open_devtools();
                Ok(())
            }
            Command::Save => self.review(Review::Save),
            Command::Import => self.import(None),
            Command::Events => self.send(json!({"toggle":"events"})),
            Command::Resize(_) | Command::Viewport if self.tape.recording() => {
                Err("Stop recording to resize".into())
            }
            Command::Viewport => self.focus("viewport"),
            Command::Resize(size) => {
                self.fixed = size;
                self.layout()?;
                self.report(
                    if size.is_some() {
                        "Fixed viewport"
                    } else {
                        "Fit to window"
                    },
                    false,
                );
                if self.current.is_some() {
                    self.page()?.focus()?;
                }
                Ok(())
            }
            Command::Demo => self.demo(),
            Command::Help => self.focus("commands"),
        }
    }

    fn demo(&mut self) -> Result<()> {
        if self.tape.recording() {
            return Err("Stop recording to open the sample".into());
        }
        match self.demo_port {
            Some(0) => self.report("Starting sample", false),
            Some(port) => self.open_demo(port)?,
            None => {
                let sender = self.sender.clone();
                std::thread::Builder::new()
                    .name("sample".into())
                    .spawn(move || {
                        if let Err(e) = crate::fixture::run(0, |port| {
                            sender.complete(Message::Fixture(Ok(port)))
                        }) {
                            sender.complete(Message::Fixture(Err(e)));
                        }
                    })?;
                self.demo_port = Some(0);
            }
        }
        Ok(())
    }

    fn open_demo(&mut self, port: u16) -> Result<()> {
        self.navigate(
            Navigation::Open,
            Some(&address::open(&format!("127.0.0.1:{port}"))?),
        )
    }

    fn handle(&mut self, message: Message) -> Result<()> {
        if self.files.reviewing() {
            match &message {
                Message::Ui(Ui::Accept { .. } | Ui::Cancel | Ui::Layout(_)) => {}
                Message::Ui(_) | Message::Guest(Guest::Address | Guest::Commands) => return Ok(()),
                #[cfg(target_os = "macos")]
                Message::Shortcut(id) if id != "quit" => return Ok(()),
                _ => {}
            }
        }
        match message {
            Message::Attached { epoch, url, size } => {
                if epoch == self.epoch {
                    if let Some(size) = size {
                        self.size = Some(size);
                        self.replay_arrival(&url, size)?;
                        self.state()?;
                    } else if self.player.is_some() {
                        self.fail_replay("Page observation unavailable")?;
                    } else if self.tape.recording() {
                        self.stop()?;
                        self.report("Recording stopped. Page observation unavailable", true);
                    }
                }
            }
            Message::Clicked { id, number, result } => self.clicked(id, number, result)?,
            Message::File(result) => self.file_result(result)?,
            Message::Fixture(result) => {
                self.demo_port = result.as_ref().ok().copied();
                let port = result?;
                if !self.files.reviewing() && !self.tape.recording() && self.player.is_none() {
                    self.open_demo(port)?;
                }
            }
            Message::Ui(ui) => self.ui(ui)?,
            Message::Guest(Guest::Size { width, height }) => {
                let size = Size { width, height };
                self.size = Some(size);
                self.replay_size(size)?;
                self.state()?;
            }
            Message::Guest(Guest::Location) => self.current_location()?,
            Message::Guest(Guest::Click {
                epoch,
                serial,
                target,
            }) => {
                if self.epoch == epoch {
                    self.capture(|r| r.click(serial, target))?;
                }
            }
            Message::Guest(Guest::Failure { epoch, failure }) => {
                if self.epoch == epoch {
                    if self.player.is_some() {
                        self.replay_failure(failure)?;
                    } else {
                        self.capture(|r| r.failure(failure))?;
                    }
                }
            }
            Message::Guest(Guest::Address) => self.command(Command::Address)?,
            Message::Guest(Guest::Commands) => self.focus("commands")?,
            Message::Load { url, finished } => {
                self.committing = !finished;
                if !finished && self.loading.is_none() {
                    self.loading = Some(Instant::now() + Duration::from_secs(12));
                }
                self.location(url, finished)?;
                if !self.files.reviewing() {
                    self.show_page(true)?;
                }
                if finished {
                    let focus = self.loading.take().is_some();
                    if self.player.is_none() {
                        self.report(
                            if self.tape.recording() {
                                "Recording"
                            } else {
                                "Ready"
                            },
                            false,
                        );
                    }
                    if focus && !self.files.reviewing() && self.player.is_none() {
                        self.page()?.focus()?;
                    }
                } else {
                    self.report("Loading", false);
                }
                self.state()?;
            }
            Message::Blocked => {
                self.loading = None;
                self.pending_nav = None;
                self.committing = false;
                self.fail_replay("Navigation blocked outside the approved origin")?;
                self.report("Navigation blocked. Check the local origin", true);
            }
            #[cfg(target_os = "macos")]
            Message::Shortcut(id) => match id.as_str() {
                "address" => self.command(Command::Address)?,
                "commands" => self.focus(&id)?,
                "back" => self.ui(Ui::Back)?,
                "forward" => self.ui(Ui::Forward)?,
                "reload" => self.ui(Ui::Reload)?,
                "import" | "save" | "record" | "stop" | "events" | "replay" | "step" | "pause"
                | "inspect" => self.command(command::parse(&format!(":{id}"))?)?,
                "quit" => self.quit = self.can_discard(),
                _ => {}
            },
        }
        Ok(())
    }

    fn ui(&mut self, action: Ui) -> Result<()> {
        match action {
            Ui::Ready => {
                self.ready = true;
                self.loading = None;
                self.window.set_visible(true);
                self.resize()?;
                self.send(json!({"commands": command::COMMANDS, "presets":viewport::PRESETS}))?;
                self.state()?;
                match self.initial.take() {
                    Some(Startup::Page(url)) => self.navigate(Navigation::Open, Some(&url))?,
                    Some(Startup::Import(path)) => self.import(Some(path))?,
                    None => self.focus("address")?,
                }
            }
            Ui::Layout(area) => {
                if area.width > 0 && area.height > 0 && self.area != Some(area) {
                    self.area = Some(area);
                    self.layout()?;
                }
            }
            Ui::Command { text } => self.command(command::parse(&text)?)?,
            Ui::Cancel => self.cancel_review()?,
            Ui::Accept { destination } => self.accept(destination)?,
            Ui::Back | Ui::Forward | Ui::Reload if self.player.is_some() => {
                return Err("Stop replay to navigate".into());
            }
            Ui::Back => self.navigate(Navigation::Back, None)?,
            Ui::Forward => self.navigate(Navigation::Forward, None)?,
            Ui::Reload => self.navigate(Navigation::Reload, None)?,
            Ui::Page if self.current.is_some() => self.page()?.focus()?,
            Ui::Drag => self.window.drag_window()?,
            _ => {}
        }
        Ok(())
    }
}
