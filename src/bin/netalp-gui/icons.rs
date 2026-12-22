//! Line icons (24×24, stroked) and the logo, drawn as inline SVG.
//!
//! SVG attributes can't read CSS variables, so callers pass the colour.

use crate::ui::*;

/// Path data per icon. Circles are written as two arcs.
fn paths(name: &str) -> &'static [&'static str] {
    match name {
        "home" => &["M3 10.5 12 4l9 6.5V20a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z"],
        "wrench" => &["M14.7 6.3a4 4 0 0 0-5.4 5.4L4 17v3h3l5.3-5.3a4 4 0 0 0 5.4-5.4l-2.5 2.5-2.4-.6-.6-2.4z"],
        "gauge" => &["M4 18a8 8 0 1 1 16 0", "m12 18 4-6"],
        "pulse" => &["M3 12h4l2-6 4 12 2-6h6"],
        "wifi" => &["M2.5 9a14 14 0 0 1 19 0", "M5.5 12.5a9.5 9.5 0 0 1 13 0", "M8.8 15.8a5 5 0 0 1 6.4 0", "M11 19a1 1 0 1 0 2 0a1 1 0 1 0 -2 0"],
        "sliders" => &["M4 7h10M18 7h2M4 17h2M10 17h10", "M14 7a2 2 0 1 0 4 0a2 2 0 1 0 -4 0", "M6 17a2 2 0 1 0 4 0a2 2 0 1 0 -4 0"],
        "clock" => &["M12 7v5l3 2", "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0"],
        "gear" => &[
            "M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0",
            "M19.4 13.5a7.6 7.6 0 0 0 0-3l2-1.6-2-3.4-2.4 1a7.5 7.5 0 0 0-2.6-1.5L14 2.5h-4l-.4 2.5A7.5 7.5 0 0 0 7 6.5l-2.4-1-2 3.4 2 1.6a7.6 7.6 0 0 0 0 3l-2 1.6 2 3.4 2.4-1a7.5 7.5 0 0 0 2.6 1.5l.4 2.5h4l.4-2.5a7.5 7.5 0 0 0 2.6-1.5l2.4 1 2-3.4z",
        ],
        "info" => &["M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0", "M12 11v5M12 8h.01"],
        "chev" => &["m9 6 6 6-6 6"],
        "down" => &["m6 9 6 6 6-6"],
        "check" => &["m5 12 5 5 9-10"],
        "x" => &["M6 6l12 12M18 6 6 18"],
        "dash" => &["M7 12h10"],
        "copy" => &["M8 10a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2z", "M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3"],
        "refresh" => &["M20 12a8 8 0 1 1-2.3-5.7M20 4v5h-5"],
        "ext" => &["M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"],
        "search" => &["M4 11a7 7 0 1 0 14 0a7 7 0 1 0 -14 0", "m20 20-3.5-3.5"],
        "pc" => &["M5 4h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z", "M8 20h8M12 16v4"],
        "router" => &["M5 13h14a2 2 0 0 1 2 2v2a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-2a2 2 0 0 1 2-2z", "M7 16h.01M11 16h.01M16 13V8M13 8.5a4 4 0 0 1 6 0"],
        "tower" => &["M4 20V10l8-6 8 6v10", "M9 20v-6h6v6"],
        "globe" => &["M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0", "M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"],
        "pen" => &["M4 20l1-4L16 5a2.1 2.1 0 0 1 3 3L8 19z", "M14 7l3 3"],
        "heart" => &["M12 20 4.5 12.5a4.8 4.8 0 0 1 6.8-6.8l.7.7.7-.7a4.8 4.8 0 0 1 6.8 6.8z"],
        "code" => &["m8 7-5 5 5 5M16 7l5 5-5 5M13.5 5l-3 14"],
        "user" => &["M5 8a4 4 0 1 0 8 0a4 4 0 1 0 -8 0", "M2 20a7 7 0 0 1 14 0", "M17 9l5 5M22 9l-5 5"],
        "eye" => &["M2.5 12s3.5-6 9.5-6 9.5 6 9.5 6-3.5 6-9.5 6-9.5-6-9.5-6z", "M9.5 12a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0", "M4 4l16 16"],
        "shield" => &["M12 3 5 6v5c0 4.6 2.9 8.3 7 10 4.1-1.7 7-5.4 7-10V6z", "m9 12 2.2 2.2L15.2 10"],
        "play" => &["M7 5v14l11-7z"],
        _ => &[],
    }
}

#[component]
pub fn Icon(name: &'static str, color: String, #[props(default = 18)] size: u32, #[props(default = 1.75)] weight: f32) -> Element {
    let s = size.to_string();
    rsx! {
        svg {
            width: "{s}",
            height: "{s}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "{color}",
            stroke_width: "{weight}",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            for d in paths(name) {
                path { d: "{d}" }
            }
        }
    }
}

/// Window-control glyphs (10×10, 1 px lines).
#[component]
pub fn Glyph(name: &'static str, color: String) -> Element {
    let d = match name {
        "min" => "M0 5.5h10",
        _ => "M0 0l10 10M10 0 0 10",
    };
    rsx! {
        svg { width: "10", height: "10", view_box: "0 0 10 10", fill: "none", stroke: "{color}", stroke_width: "1",
            path { d: "{d}" }
        }
    }
}

/// The Netalp emblem (Network Guardian). The brand guide allows it from
/// 48 px up; smaller places use the [`Wordmark`].
#[component]
pub fn Emblem(size: u32, ink: String) -> Element {
    let s = size.max(48).to_string();
    rsx! {
        svg { width: "{s}", height: "{s}", view_box: crate::brand::EMBLEM_VIEW, role: "img", "aria-label": "Netalp",
            path { d: crate::brand::EMBLEM, fill: "{ink}", fill_rule: "evenodd" }
        }
    }
}

/// The "Netalp" wordmark, `height` px tall.
#[component]
pub fn Wordmark(height: u32, ink: String) -> Element {
    let w = (height as f32 * crate::brand::WORDMARK_RATIO).round().to_string();
    let h = height.to_string();
    rsx! {
        svg { width: "{w}", height: "{h}", view_box: crate::brand::WORDMARK_VIEW, role: "img", "aria-label": "Netalp",
            path { d: crate::brand::WORDMARK, fill: "{ink}", fill_rule: "evenodd" }
        }
    }
}
