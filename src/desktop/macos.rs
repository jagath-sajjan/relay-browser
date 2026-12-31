use std::sync::Arc;

use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem as Native, Submenu};

use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView};
use relay::viewport::{Area, Size};
use wry::{WebView, WebViewExtMacOS};

use super::{Message, Result, Sender};

pub fn menu(sender: Sender) -> Result<Menu> {
    let item = |id: &str, title: &str, shortcut: &str| -> Result<MenuItem> {
        Ok(MenuItem::with_id(id, title, true, Some(shortcut.parse()?)))
    };
    let app = Submenu::with_items(
        "RELAY",
        true,
        &[
            &Native::about(Some("About RELAY"), None),
            &Native::separator(),
            &Native::hide(Some("Hide RELAY")),
            &Native::hide_others(None),
            &Native::show_all(None),
            &Native::separator(),
            &item("quit", "Quit RELAY", "Cmd+Q")?,
        ],
    )?;
    let edit = Submenu::with_items(
        "Edit",
        true,
        &[
            &Native::undo(None),
            &Native::redo(None),
            &Native::separator(),
            &Native::cut(None),
            &Native::copy(None),
            &Native::paste(None),
            &Native::select_all(None),
        ],
    )?;
    let browser = Submenu::with_items(
        "Browser",
        true,
        &[
            &item("address", "Open Address", "Cmd+L")?,
            &item("commands", "Commands", "Cmd+K")?,
            &Native::separator(),
            &item("back", "Back", "Cmd+BracketLeft")?,
            &item("forward", "Forward", "Cmd+BracketRight")?,
            &item("reload", "Reload", "Cmd+R")?,
            &item("inspect", "Inspect Page", "Cmd+Alt+I")?,
            &Native::separator(),
            &Native::close_window(None),
        ],
    )?;
    let session = Submenu::with_items(
        "Session",
        true,
        &[
            &item("import", "Import Session…", "Cmd+O")?,
            &item("save", "Save Session…", "Cmd+S")?,
            &Native::separator(),
            &item("record", "Record", "Cmd+Shift+R")?,
            &item("stop", "Stop", "Cmd+Shift+S")?,
            &item("events", "Events", "Cmd+Shift+E")?,
            &Native::separator(),
            &item("replay", "Replay…", "Cmd+Shift+P")?,
            &item("step", "Next Step", "Cmd+Enter")?,
            &item("pause", "Pause or Resume", "Cmd+Shift+Space")?,
        ],
    )?;
    let menu = Menu::with_items(&[&app, &edit, &browser, &session])?;
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        sender.post(Message::Shortcut(event.id.0));
    })));
    menu.init_for_nsapp();
    Ok(menu)
}

pub struct Viewport {
    container: Retained<NSView>,
}

impl Viewport {
    pub fn new(page: &WebView) -> Result<Self> {
        let native = page.webview();
        let root = native
            .window()
            .and_then(|window| window.contentView())
            .ok_or("Missing content view")?;
        let container = NSView::new(MainThreadMarker::new().ok_or("Missing main thread")?);
        container.setHidden(true);
        container.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        root.addSubview(&container);
        native.removeFromSuperview();
        native.setAutoresizingMask(NSAutoresizingMaskOptions::empty());
        container.addSubview(&native);
        Ok(Self { container })
    }

    pub fn place(&mut self, page: &WebView, rect: Area, size: Size, _zoom: f64) -> Result<()> {
        let native = page.webview();
        let root = native
            .window()
            .and_then(|window| window.contentView())
            .ok_or("Missing content view")?;
        let mut frame = root.bounds();
        frame.origin.x = f64::from(rect.x);
        frame.origin.y = frame.size.height - f64::from(rect.y + rect.height);
        frame.size.width = f64::from(rect.width);
        frame.size.height = f64::from(rect.height);
        self.container.setFrame(frame);
        // Scale outside WebKit so media queries see the exact requested CSS dimensions.
        let mut content = frame;
        content.origin.x = 0.0;
        content.origin.y = 0.0;
        content.size.width = f64::from(size.width);
        content.size.height = f64::from(size.height);
        self.container.setBounds(content);
        native.setFrame(content);
        Ok(())
    }

    pub fn show(&self, page: &WebView, visible: bool) -> Result<()> {
        page.set_visible(visible)?;
        self.container.setHidden(!visible);
        Ok(())
    }
}
