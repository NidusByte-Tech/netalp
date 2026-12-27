//! The page scrollbar.
//!
//! Blitz scrolls a page with the mouse wheel but draws no scrollbar and has no
//! scroll events, so the shell does it: it reads the size and position of the
//! page's `.content` element, handles the mouse over the bar, and tells the
//! `Scrollbar` component (app.rs) where to draw it. Lengths are CSS pixels.

use blitz_shell::View;
use anyrender_vello::VelloWindowRenderer;
use dioxus_native_dom::DioxusDocument;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::task::{Poll, Waker};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};

/// Shortest thumb, so it can still be grabbed on very long pages.
const MIN_THUMB: f64 = 36.0;
/// Width of the zone at the right edge of the page that reacts to the mouse
/// (inside the page's own padding, so it covers no other control).
const ZONE: f64 = 18.0;

/// Where the bar is drawn, in window coordinates.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bar {
    /// Right edge of the page.
    pub right: f64,
    pub top: f64,
    pub height: f64,
    /// Thumb position from the top of the track.
    pub thumb: f64,
    pub thumb_height: f64,
    /// The mouse is over the bar or drags it.
    pub hot: bool,
}

impl Bar {
    /// The bar for a page `view` tall whose content can move by `max`, or
    /// nothing when it all fits.
    fn new(right: f64, top: f64, view: f64, offset: f64, max: f64) -> Option<Bar> {
        // Half a pixel can be left over from rounding in the layout.
        if view < MIN_THUMB * 2.0 || max < 1.0 {
            return None;
        }
        // A little air at the bottom, where the panel has round corners.
        let height = view - 12.0;
        let thumb_height = (height * view / (view + max)).clamp(MIN_THUMB, height);
        let thumb = (height - thumb_height) * (offset / max).clamp(0.0, 1.0);
        Some(Bar { right, top, height, thumb, thumb_height, hot: false })
    }

    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.right - ZONE && x <= self.right && y >= self.top && y <= self.top + self.height
    }

    /// Scroll offset that puts the top of the thumb at `y` (window coordinate).
    fn offset_at(&self, y: f64, max: f64) -> f64 {
        let room = self.height - self.thumb_height;
        if room <= 0.0 {
            return 0.0;
        }
        ((y - self.top) / room).clamp(0.0, 1.0) * max
    }
}

struct Shared {
    bar: Option<Bar>,
    changed: bool,
    waker: Option<Waker>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared { bar: None, changed: false, waker: None });
/// Set by [`to_top`] until the shell has moved the page.
static TO_TOP: AtomicBool = AtomicBool::new(false);

/// Resolves with the new bar the next time it changes.
pub async fn changed() -> Option<Bar> {
    std::future::poll_fn(|cx| {
        let mut s = SHARED.lock().unwrap_or_else(|e| e.into_inner());
        if std::mem::take(&mut s.changed) {
            return Poll::Ready(s.bar);
        }
        s.waker = Some(cx.waker().clone());
        Poll::Pending
    })
    .await
}

/// Scrolls the page to its top, e.g. to show a form that opened there.
pub fn to_top() {
    TO_TOP.store(true, Ordering::Relaxed);
}

fn publish(bar: Option<Bar>) {
    let mut s = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    if s.bar == bar {
        return;
    }
    s.bar = bar;
    s.changed = true;
    let waker = s.waker.take();
    drop(s);
    if let Some(w) = waker {
        w.wake();
    }
}

type Window = View<VelloWindowRenderer>;

/// The scrolling element of the open page and what the bar needs from it.
struct Page {
    node: usize,
    max: f64,
    bar: Option<Bar>,
}

fn page(view: &mut Window) -> Option<Page> {
    let doc = view.downcast_doc_mut::<DioxusDocument>();
    let id = doc.inner.query_selector(".content").ok()??;
    let node = doc.inner.get_node(id)?;
    let size = node.final_layout.size;
    if size.height <= 0.0 {
        return None; // not laid out yet
    }
    let max = node.final_layout.scroll_height() as f64;
    // `absolute_position` takes off the element's own scroll offset too.
    let at = node.absolute_position(node.scroll_offset.x as f32, 0.0);
    let top = at.y as f64 + node.scroll_offset.y;
    let bar = Bar::new((at.x + size.width) as f64, top, size.height as f64, node.scroll_offset.y, max);
    Some(Page { node: id, max, bar })
}

/// Mouse state of the scrollbar, kept by the shell.
#[derive(Default)]
pub struct Scroller {
    mouse: (f64, f64),
    hover: bool,
    /// While dragging: distance from the top of the thumb to the mouse.
    grab: Option<f64>,
    /// Debug builds: the page that `NETALP_DEV_SCROLL` was applied to.
    #[cfg(debug_assertions)]
    dev_node: Option<usize>,
}

impl Scroller {
    /// Looks at a window event before the page gets it. True: the event was
    /// for the scrollbar, the page must not see it.
    pub fn event(&mut self, view: &mut Window, event: &WindowEvent) -> bool {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f64>(view.window.scale_factor());
                self.mouse = (p.x, p.y);
                let Some(page) = page(view) else { return false };
                let Some(bar) = page.bar else { return false };
                if let Some(grab) = self.grab {
                    self.set(view, &page, bar.offset_at(p.y - grab, page.max));
                    return true;
                }
                let over = !searching(view) && bar.contains(p.x, p.y);
                self.set_hover(view, over);
                false
            }
            WindowEvent::CursorLeft { .. } => {
                self.set_hover(view, false);
                false
            }
            WindowEvent::Focused(false) => {
                self.grab = None;
                self.set_hover(view, false);
                false
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if self.hover => {
                let Some(page) = page(view) else { return false };
                let Some(bar) = page.bar else { return false };
                let y = self.mouse.1;
                let on_thumb = y - bar.top - bar.thumb;
                if (0.0..=bar.thumb_height).contains(&on_thumb) {
                    self.grab = Some(on_thumb);
                } else {
                    // Beside the thumb: bring its middle here and keep dragging.
                    let grab = bar.thumb_height / 2.0;
                    self.grab = Some(grab);
                    self.set(view, &page, bar.offset_at(y - grab, page.max));
                }
                true
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } if self.grab.is_some() => {
                self.grab = None;
                let hover = page(view).and_then(|p| p.bar).is_some_and(|b| b.contains(self.mouse.0, self.mouse.1));
                self.set_hover(view, hover);
                view.request_redraw();
                true
            }
            // The bar is drawn beside the page, so the wheel would miss it.
            WindowEvent::MouseWheel { delta, .. } if self.hover => {
                let Some(page) = page(view) else { return false };
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y as f64 * 20.0,
                    MouseScrollDelta::PixelDelta(p) => p.y,
                };
                let doc = view.downcast_doc_mut::<DioxusDocument>();
                let now = doc.inner.get_node(page.node).map_or(0.0, |n| n.scroll_offset.y);
                self.set(view, &page, now - dy);
                true
            }
            _ => false,
        }
    }

    /// After a frame was drawn: keeps the offset in range and updates the bar.
    pub fn drawn(&mut self, view: &mut Window) {
        let Some(page) = page(view) else { return publish(None) };
        let doc = view.downcast_doc_mut::<DioxusDocument>();
        let mut now = doc.inner.get_node(page.node).map_or(0.0, |n| n.scroll_offset.y);
        #[cfg(debug_assertions)]
        if self.dev_node != Some(page.node) {
            self.dev_node = Some(page.node);
            if let Some(y) = std::env::var("NETALP_DEV_SCROLL").ok().and_then(|v| v.parse::<f64>().ok()) {
                now = y;
            }
        }
        if TO_TOP.swap(false, Ordering::Relaxed) {
            now = 0.0;
        }
        // The list may have become shorter (another filter) while scrolled down.
        self.set(view, &page, now);
        let bar = self::page(view).and_then(|p| p.bar);
        if bar.is_none() {
            self.hover = false;
            self.grab = None;
        }
        publish(bar.map(|b| Bar { hot: self.hover || self.grab.is_some(), ..b }));
    }

    fn set(&self, view: &mut Window, page: &Page, offset: f64) {
        let offset = offset.clamp(0.0, page.max.max(0.0));
        let doc = view.downcast_doc_mut::<DioxusDocument>();
        if let Some(n) = doc.inner.get_node_mut(page.node) {
            if n.scroll_offset.y != offset {
                n.scroll_offset.y = offset;
                view.request_redraw();
            }
        }
    }

    fn set_hover(&mut self, view: &Window, on: bool) {
        if self.hover != on {
            self.hover = on;
            view.request_redraw();
        }
    }
}

/// The page search covers the page, and its bar, while open.
fn searching(view: &mut Window) -> bool {
    view.downcast_doc_mut::<DioxusDocument>().inner.get_element_by_id(crate::shell::SEARCH_ID).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_bar_when_the_page_fits() {
        assert_eq!(Bar::new(1000.0, 100.0, 400.0, 0.0, 0.0), None);
        assert_eq!(Bar::new(1000.0, 100.0, 400.0, 0.0, 0.4), None);
    }

    #[test]
    fn thumb_follows_the_page() {
        let top = Bar::new(1000.0, 100.0, 412.0, 0.0, 412.0).unwrap();
        assert_eq!((top.height, top.thumb, top.thumb_height), (400.0, 0.0, 200.0));
        let end = Bar::new(1000.0, 100.0, 412.0, 412.0, 412.0).unwrap();
        assert_eq!(end.thumb + end.thumb_height, end.height);
        let long = Bar::new(1000.0, 100.0, 412.0, 0.0, 100_000.0).unwrap();
        assert_eq!(long.thumb_height, MIN_THUMB);
    }

    #[test]
    fn dragging_is_the_reverse_of_drawing() {
        let max = 900.0;
        for offset in [0.0, 123.0, 450.0, 900.0] {
            let b = Bar::new(1000.0, 100.0, 412.0, offset, max).unwrap();
            assert!((b.offset_at(b.top + b.thumb, max) - offset).abs() < 1e-6);
        }
        let b = Bar::new(1000.0, 100.0, 412.0, 0.0, max).unwrap();
        assert_eq!(b.offset_at(-500.0, max), 0.0);
        assert_eq!(b.offset_at(5000.0, max), max);
    }

    #[test]
    fn only_the_right_edge_reacts() {
        let b = Bar::new(1000.0, 100.0, 412.0, 0.0, 300.0).unwrap();
        assert!(b.contains(990.0, 300.0));
        assert!(!b.contains(970.0, 300.0));
        assert!(!b.contains(990.0, 50.0));
    }
}
