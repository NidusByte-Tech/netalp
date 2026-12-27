//! Window launcher for the Dioxus Native (Blitz) UI.
//!
//! `dioxus_native::launch` does not hand the winit window to components, and
//! Netalp draws its own title bar (no system frame), so it needs the window to
//! drag and minimize it. The window has a fixed size and opens centered. This launcher is the setup of
//! `dioxus_native::launch_cfg` minus networking and hot reload, plus a
//! [`WindowCtl`] context that components use for those window commands.

use blitz_shell::{create_default_event_loop, BlitzApplication, BlitzShellEvent, View, WindowConfig};
use anyrender_vello::VelloWindowRenderer;
use dioxus_core::{provide_context, Element, ScopeId, VirtualDom};
use dioxus_native_dom::{DioxusDocument, DocumentConfig};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::{Window, WindowAttributes, WindowId};

/// Ctrl+K (Cmd+K on macOS). Key events reach only the focused element, so the
/// shell catches this one and wakes the task waiting in [`search_key`].
static SEARCH_KEY: Mutex<(bool, Option<Waker>)> = Mutex::new((false, None));
/// Set by [`focus_search`] until the search field exists and has the focus.
static FOCUS_SEARCH: AtomicBool = AtomicBool::new(false);
pub const SEARCH_ID: &str = "search-field";

/// Resolves the next time the search shortcut is pressed.
pub async fn search_key() {
    std::future::poll_fn(|cx| {
        let mut k = SEARCH_KEY.lock().unwrap_or_else(|e| e.into_inner());
        if std::mem::take(&mut k.0) {
            return Poll::Ready(());
        }
        k.1 = Some(cx.waker().clone());
        Poll::Pending
    })
    .await
}

/// Moves the keyboard focus to the search field once it is on the page.
pub fn focus_search() {
    FOCUS_SEARCH.store(true, Ordering::Relaxed);
}

/// Window commands for the custom title bar. Available as a context.
#[derive(Clone)]
pub struct WindowCtl(Arc<Window>);

impl WindowCtl {
    /// Starts moving the window with the mouse (call on mouse down).
    pub fn drag(&self) {
        let _ = self.0.drag_window();
    }

    pub fn minimize(&self) {
        self.0.set_minimized(true);
    }

    /// True when the operating system uses a dark theme (dark if unknown).
    pub fn system_dark(&self) -> bool {
        self.0.theme().is_none_or(|t| t == winit::window::Theme::Dark)
    }

    pub fn set_title(&self, title: &str) {
        self.0.set_title(title);
    }

    pub fn close(&self) {
        std::process::exit(0);
    }
}

struct App {
    pending: Option<WindowConfig<VelloWindowRenderer>>,
    inner: BlitzApplication<VelloWindowRenderer>,
    proxy: EventLoopProxy<BlitzShellEvent>,
    mods: ModifiersState,
    scroller: crate::scroll::Scroller,
}

impl App {
    fn apply_focus(&mut self) {
        if !FOCUS_SEARCH.load(Ordering::Relaxed) {
            return;
        }
        for view in self.inner.windows.values_mut() {
            let doc = view.downcast_doc_mut::<DioxusDocument>();
            if let Some(id) = doc.inner.get_element_by_id(SEARCH_ID) {
                doc.inner.set_focus_to(id);
                FOCUS_SEARCH.store(false, Ordering::Relaxed);
                view.request_redraw();
            }
        }
    }
}

impl ApplicationHandler<BlitzShellEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(config) = self.pending.take() {
            let mut view = View::init(config, event_loop, &self.proxy);
            round_corners(&view.window);
            fit(&view.window);
            center(&view.window);
            view.window.set_visible(true);
            let ctl = WindowCtl(view.window.clone());
            let id = view.window_id();
            let doc = view.downcast_doc_mut::<DioxusDocument>();
            doc.vdom.in_scope(ScopeId::ROOT, move || {
                provide_context(ctl);
            });
            doc.initial_build();
            view.request_redraw();
            self.inner.windows.insert(id, view);
        }
        self.inner.resumed(event_loop);
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.inner.suspended(event_loop);
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        self.inner.new_events(event_loop, cause);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            std::process::exit(0);
        }
        if let WindowEvent::ModifiersChanged(m) = &event {
            self.mods = m.state();
        }
        if let WindowEvent::KeyboardInput { event: key, .. } = &event {
            let ctrl = if cfg!(target_os = "macos") { self.mods.super_key() } else { self.mods.control_key() };
            if ctrl && !self.mods.alt_key() && key.physical_key == PhysicalKey::Code(KeyCode::KeyK) {
                if key.state == ElementState::Pressed && !key.repeat {
                    let mut k = SEARCH_KEY.lock().unwrap_or_else(|e| e.into_inner());
                    k.0 = true;
                    let waker = k.1.take();
                    drop(k);
                    if let Some(w) = waker {
                        w.wake();
                    }
                }
                return;
            }
        }
        if let Some(view) = self.inner.windows.get_mut(&id) {
            if self.scroller.event(view, &event) {
                return;
            }
        }
        let drawn = matches!(event, WindowEvent::RedrawRequested);
        self.inner.window_event(event_loop, id, event);
        if let Some(view) = self.inner.windows.get_mut(&id).filter(|_| drawn) {
            self.scroller.drawn(view);
        }
        self.apply_focus();
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: BlitzShellEvent) {
        self.inner.user_event(event_loop, event);
        self.apply_focus();
    }
}

/// Makes the window smaller on screens it doesn't fit (it can't be resized by
/// hand), leaving room for a taskbar.
fn fit(window: &Window) {
    let Some(m) = window.current_monitor().or_else(|| window.primary_monitor()) else { return };
    let (area, size) = (m.size(), window.inner_size());
    let bar = (56.0 * m.scale_factor()) as u32;
    let (w, h) = (size.width.min(area.width), size.height.min(area.height.saturating_sub(bar)));
    if (w, h) != (size.width, size.height) && w > 0 && h > 0 {
        let _ = window.request_inner_size(winit::dpi::PhysicalSize::new(w, h));
    }
}

/// Moves the window to the middle of its monitor (the primary one if unknown).
/// It is created hidden (see `attributes` in main.rs), so it doesn't jump.
fn center(window: &Window) {
    let Some(m) = window.current_monitor().or_else(|| window.primary_monitor()) else { return };
    let (area, at, size) = (m.size(), m.position(), window.outer_size());
    let x = at.x + (area.width.saturating_sub(size.width) / 2) as i32;
    let y = at.y + (area.height.saturating_sub(size.height) / 2) as i32;
    window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
}

/// Opens the window and runs `root` until the window closes.
pub fn launch(root: fn() -> Element, attributes: WindowAttributes) {
    let event_loop = create_default_event_loop::<BlitzShellEvent>();
    let proxy = event_loop.create_proxy();
    let vdom = VirtualDom::new(root);
    let doc = DioxusDocument::new(vdom, DocumentConfig::default());
    let renderer = VelloWindowRenderer::new();
    let config = WindowConfig::with_attributes(Box::new(doc) as _, renderer, attributes);
    let mut app = App { pending: Some(config), inner: BlitzApplication::new(proxy.clone()), proxy, mods: ModifiersState::empty(), scroller: Default::default() };
    event_loop.run_app(&mut app).expect("event loop failed");
}

/// Windows 11: ask DWM for its rounded window corners (with the system border
/// and shadow), which a window without a system frame does not get by itself.
/// Windows 10 ignores the attribute. macOS gets its corners from the window
/// style (see `attributes` in main.rs); X11 windows stay square.
#[cfg(windows)]
fn round_corners(window: &Window) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const core::ffi::c_void, size: u32) -> i32;
    }
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: u32 = 2;
    let Ok(handle) = window.window_handle() else { return };
    if let RawWindowHandle::Win32(h) = handle.as_raw() {
        let pref = DWMWCP_ROUND;
        // SAFETY: a valid HWND of this process and a pointer to a u32 that
        // outlives the call, with its size; failure only means square corners.
        unsafe {
            DwmSetWindowAttribute(h.hwnd.get(), DWMWA_WINDOW_CORNER_PREFERENCE, (&pref as *const u32).cast(), 4);
        }
    }
}

#[cfg(not(windows))]
fn round_corners(_window: &Window) {}
