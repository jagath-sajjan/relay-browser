use std::{cell::RefCell, rc::Rc};

use base64::{Engine, engine::general_purpose::STANDARD};
use relay::{address, recording::Failure, session::Target, viewport::Area};
use serde::Deserialize;
use tao::window::Window;
use url::Url;
use wry::{NewWindowResponse, PageLoadEvent, WebView, WebViewBuilder};

use super::{
    Message, Result, Sender,
    platform::{Host, bounds},
};

#[derive(Clone, Default)]
pub struct Policy(Rc<RefCell<Option<String>>>);

impl Policy {
    pub fn restrict(&self, origin: Option<String>) {
        self.0.replace(origin);
    }

    pub fn permits(&self, url: &Url) -> bool {
        self.0
            .borrow()
            .as_ref()
            .is_none_or(|origin| *origin == address::origin(url))
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Ui {
    Ready,
    Layout(Area),
    Command { text: String },
    Accept { destination: Option<String> },
    Cancel,
    Back,
    Forward,
    Reload,
    Page,
    Drag,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Guest {
    Size {
        width: u32,
        height: u32,
    },
    Location,
    Click {
        epoch: u32,
        serial: u32,
        target: Option<Target>,
    },
    Failure {
        epoch: u32,
        failure: Failure,
    },
    Address,
    Commands,
}

fn private_view(builder: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
    builder
        .with_incognito(true)
        .with_autoplay(false)
        .with_general_autofill_enabled(false)
        .with_focused(false)
        .with_download_started_handler(|_, _| false)
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
}

pub fn chrome(host: &mut Host, window: &Window, sender: Sender) -> Result<WebView> {
    let size = window.inner_size().to_logical::<u32>(window.scale_factor());
    let view = host.child(window, |builder| {
        private_view(builder)
            .with_bounds(bounds(0, 0, size.width, size.height))
            .with_devtools(false)
            .with_navigation_handler(|url| url == "about:blank")
            .with_ipc_handler(move |request| {
                if request.body().len() <= 8192
                    && let Ok(event) = serde_json::from_str(request.body())
                {
                    sender.post(Message::Ui(event));
                }
            })
    })?;
    let html = include_str!("../../ui/index.html")
        .replace("{{os}}", std::env::consts::OS)
        .replace("{{style}}", include_str!("../../ui/chrome.css"))
        .replace("{{script}}", include_str!("../../ui/chrome.js"))
        .replace(
            "{{regular}}",
            &STANDARD.encode(include_bytes!("../../assets/IBMPlexMono-Regular.woff2")),
        )
        .replace(
            "{{strong}}",
            &STANDARD.encode(include_bytes!("../../assets/IBMPlexMono-SemiBold.woff2")),
        );
    view.load_html(&html)?;
    Ok(view)
}

pub fn page(host: &mut Host, window: &Window, sender: Sender, guard: Policy) -> Result<WebView> {
    let policy = sender.clone();
    let load = sender.clone();
    host.child(window, |builder| {
        private_view(builder)
            .with_visible(false)
            .with_bounds(bounds(0, 0, 1, 1))
            .with_devtools(true)
            .with_navigation_handler(move |url| {
                if address::parse(&url).is_ok_and(|url| guard.permits(&url)) {
                    true
                } else {
                    policy.post(Message::Blocked);
                    false
                }
            })
            .with_initialization_script(include_str!("../../ui/page.js"))
            .with_on_page_load_handler(move |phase, url| {
                if let Ok(url) = address::parse(&url) {
                    load.post(Message::Load {
                        url,
                        finished: matches!(phase, PageLoadEvent::Finished),
                    });
                }
            })
            .with_ipc_handler(move |request| {
                if request.body().len() <= 4096
                    && let Ok(event) = serde_json::from_str(request.body())
                {
                    sender.post(Message::Guest(event));
                }
            })
    })
}
