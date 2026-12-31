use tao::{
    dpi::LogicalSize,
    event_loop::EventLoop,
    window::{Theme, Window, WindowBuilder},
};
use wry::{Rect, WebView, WebViewBuilder};

use super::Result;
use std::path::PathBuf;

pub fn window(events: &EventLoop<()>) -> Result<Window> {
    let screen = events
        .primary_monitor()
        .map(|m| m.size().to_logical::<u32>(m.scale_factor()));
    let (width, height) = screen.map_or((1180, 720), |s| {
        (
            s.width.saturating_sub(64).clamp(680, 1440),
            s.height.saturating_sub(96).clamp(420, 920),
        )
    });
    let builder = WindowBuilder::new()
        .with_title("RELAY")
        .with_theme(Some(Theme::Dark))
        .with_background_color((13, 13, 13, 255))
        .with_inner_size(LogicalSize::new(width, height))
        .with_min_inner_size(LogicalSize::new(680, 420))
        .with_visible(false);
    #[cfg(target_os = "macos")]
    let builder = {
        use tao::{dpi::LogicalPosition, platform::macos::WindowBuilderExtMacOS};
        builder
            .with_title_hidden(true)
            .with_titlebar_transparent(true)
            .with_fullsize_content_view(true)
            .with_automatic_window_tabbing(false)
            .with_traffic_light_inset(LogicalPosition::new(14, 28))
    };
    let window = builder.build(events)?;
    if let Some(screen) = screen {
        window.set_outer_position(tao::dpi::LogicalPosition::new(
            screen.width.saturating_sub(width) / 2,
            screen.height.saturating_sub(height) / 2,
        ));
    }
    Ok(window)
}

pub struct Host {
    #[cfg(target_os = "linux")]
    fixed: gtk::Fixed,
    #[cfg(windows)]
    context: wry::WebContext,
}

impl Host {
    pub fn new(_window: &Window) -> Result<Self> {
        #[cfg(target_os = "linux")]
        let fixed = {
            use gtk::prelude::*;
            use tao::platform::unix::WindowExtUnix;
            let overlay = gtk::Overlay::new();
            let fixed = gtk::Fixed::new();
            overlay.add(&gtk::DrawingArea::new());
            overlay.add_overlay(&fixed);
            _window
                .default_vbox()
                .ok_or("Missing GTK window")?
                .pack_start(&overlay, true, true, 0);
            overlay.show_all();
            fixed
        };
        #[cfg(windows)]
        let context = {
            let local = std::env::var_os("LOCALAPPDATA").ok_or("Missing local app data folder")?;
            wry::WebContext::new(Some(
                std::path::PathBuf::from(local)
                    .join("RELAY")
                    .join("WebView2"),
            ))
        };
        Ok(Self {
            #[cfg(target_os = "linux")]
            fixed,
            #[cfg(windows)]
            context,
        })
    }

    pub fn child<'a>(
        &'a mut self,
        _window: &'a Window,
        configure: impl FnOnce(WebViewBuilder<'a>) -> WebViewBuilder<'a>,
    ) -> Result<WebView> {
        #[cfg(windows)]
        let builder = {
            use wry::WebViewBuilderExtWindows;
            WebViewBuilder::new_with_web_context(&mut self.context).with_additional_browser_args("")
        };
        #[cfg(not(windows))]
        let builder = WebViewBuilder::new();
        let builder = configure(builder);
        #[cfg(target_os = "linux")]
        {
            use webkit2gtk::{DownloadExt, WebContextExt, WebViewExt};
            use wry::{WebViewBuilderExtUnix, WebViewExtUnix};
            // A WebKit process may start during construction. Set policy on its context first.
            let context = webkit2gtk::WebContext::new_ephemeral();
            context.set_sandbox_enabled(true);
            context.connect_download_started(|_, download| download.cancel());
            let first = webkit2gtk::WebView::with_context(&context);
            let view = builder.with_related_view(first).build_gtk(&self.fixed)?;
            if view.webview().context().as_ref() != Some(&context)
                || !context.is_sandbox_enabled()
                || !context.is_ephemeral()
            {
                return Err("WebKit requires a private sandboxed context".into());
            }
            Ok(view)
        }
        #[cfg(not(target_os = "linux"))]
        Ok(builder.build_as_child(_window)?)
    }
}

pub fn bounds(left: u32, top: u32, width: u32, height: u32) -> Rect {
    Rect {
        position: wry::dpi::LogicalPosition::new(left, top).into(),
        size: wry::dpi::LogicalSize::new(width, height).into(),
    }
}

#[cfg(target_os = "macos")]
pub use super::macos::Viewport;

#[cfg(not(target_os = "macos"))]
pub struct Viewport {
    zoom: f64,
}

#[cfg(not(target_os = "macos"))]
impl Viewport {
    pub fn new(_page: &WebView) -> Result<Self> {
        Ok(Self { zoom: 1.0 })
    }

    pub fn place(
        &mut self,
        page: &WebView,
        rect: relay::viewport::Area,
        _size: relay::viewport::Size,
        zoom: f64,
    ) -> Result<()> {
        if self.zoom != zoom {
            page.zoom(zoom)?;
            self.zoom = zoom;
        }
        page.set_bounds(bounds(rect.x, rect.y, rect.width, rect.height))?;
        Ok(())
    }

    pub fn show(&self, page: &WebView, visible: bool) -> Result<()> {
        page.set_visible(visible)?;
        Ok(())
    }
}

#[cfg(not(target_os = "linux"))]
pub fn discard(window: &Window) -> bool {
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
    MessageDialog::new()
        .set_parent(window)
        .set_title("Discard unsaved session?")
        .set_description("The recorded events will be lost.")
        .set_level(MessageLevel::Warning)
        .set_buttons(MessageButtons::OkCancel)
        .show()
        == MessageDialogResult::Ok
}

#[cfg(target_os = "linux")]
pub fn discard(window: &Window) -> bool {
    use gtk::{ButtonsType, DialogFlags, MessageDialog, MessageType, ResponseType, prelude::*};
    use tao::platform::unix::WindowExtUnix;
    let dialog = MessageDialog::new(
        Some(window.gtk_window()),
        DialogFlags::MODAL,
        MessageType::Warning,
        ButtonsType::OkCancel,
        "Discard unsaved session?",
    );
    let result = dialog.run();
    dialog.close();
    result == ResponseType::Ok
}

#[cfg(not(target_os = "linux"))]
pub fn choose_file(window: &Window, save: bool) -> Option<PathBuf> {
    let dialog = rfd::FileDialog::new()
        .set_parent(window)
        .add_filter("RELAY session", &["relay"]);
    if save {
        dialog
            .set_title("Save session")
            .set_file_name("session.relay")
            .save_file()
    } else {
        dialog.set_title("Import session").pick_file()
    }
}

#[cfg(target_os = "linux")]
pub fn choose_file(window: &Window, save: bool) -> Option<PathBuf> {
    use gtk::{FileChooserAction, FileChooserNative, FileFilter, ResponseType, prelude::*};
    use tao::platform::unix::WindowExtUnix;

    let (title, action) = if save {
        ("Save session", FileChooserAction::Save)
    } else {
        ("Import session", FileChooserAction::Open)
    };
    let dialog = FileChooserNative::new(Some(title), Some(window.gtk_window()), action, None, None);
    dialog.set_modal(true);
    dialog.set_local_only(true);
    let filter = FileFilter::new();
    filter.add_pattern("*.relay");
    filter.set_name(Some("RELAY session"));
    dialog.add_filter(filter);
    if save {
        dialog.set_current_name("session.relay");
        dialog.set_do_overwrite_confirmation(true);
    }
    if dialog.run() == ResponseType::Accept {
        dialog.filename()
    } else {
        None
    }
}
