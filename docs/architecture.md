# Architecture

RELAY is one Rust package. The library builds without desktop dependencies. The binary owns the window, event loop and engine adapters. Portable code treats URLs and actions as data. No page has a handle to a file dialog or host command dispatcher.

## Embedding decision

[Tao](https://docs.rs/tao/) integrates GTK's event loop as well as AppKit and Win32. [Wry](https://docs.rs/wry/) provides native child views, history, document start scripts, messages, bounds and page zoom. Two sibling views cost an extra renderer but keep untrusted content separate from the bundled, offline controls. A real top level page retains its own origin, CSP, storage and styles. No iframe, HTTP proxy, browser extension, local control server or Node runtime is required.

* macOS uses WKWebView. The app links the system framework on Apple Silicon.
* Linux uses GTK 3 and WebKitGTK 4.1. A GTK container avoids Wry's X11 only child path. [Sandbox configuration](https://webkitgtk.org/reference/webkit2gtk/stable/method.WebContext.set_sandbox_enabled.html) must precede page loads.
* Windows uses the [Evergreen WebView2 Runtime](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution). Pass explicit empty browser arguments to retain SmartScreen. Wry 0.58.3 disables it in its defaults.

Winit would require separate GTK event handling. A custom widget toolkit or GPU canvas would also have to implement text editing, accessibility and font scaling. AppKit alone offers deeper engine hooks at the cost of distinct interfaces on every OS. The alternative if system views fall short is [CEF](https://github.com/chromiumembedded/cef) with its sandboxed helpers. Developers would get more consistent Chromium behavior and deeper network visibility, at the cost of a bundled runtime, third party notices and shipping security updates ourselves.

## Recording and replay

The page view is created on first navigation. Its document script observes top level clicks, history, fetch and XMLHttpRequest while a session is active. Workers, subframes and early requests before the document hook is armed are outside capture. Page reports are untrusted. They cannot approve a replay, issue commands or access files. Top level navigation is limited to loopback and pinned to one origin during a session. The page can still make normal network requests.

The host sleeps between events, bounds the message queue at 256 and permits one file operation at a time. The replay controller verifies click targets and checks navigation and failure observations separately. DOM activation cannot reproduce trusted input requirements, typing or gestures. Measurements use CSS pixels and preserve the page's own styling.

## Distribution

Tao is Apache 2.0. Wry and Muda offer MIT or Apache 2.0. Rfd is MIT. The engines are supplied by the system or installed separately. [WebKit](https://webkit.org/licensing-webkit/) contains LGPL and BSD components. Do not copy system frameworks into archives. Preserve the WebView2 SDK terms for any redistributed loader. IBM Plex Mono Regular and SemiBold are the complete WOFF2 files from [IBM](https://github.com/IBM/plex) package `@ibm/plex-mono` 2.5.0, under the included SIL OFL.
