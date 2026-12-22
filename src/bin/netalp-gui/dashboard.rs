//! The dashboard: the way to the internet, the eight checks, live traffic,
//! the last speed test, this week's data and quick actions.
//!
//! Opening it sends nothing: traffic comes from the adapters' own counters,
//! and the connection is only tested when the user asks.

use crate::app::{screenshot_mode, use_ui, Page, Pal, Ui};
use crate::icons::Icon;
use crate::pages::{btn, live_adapters, use_tracks, Track};
use crate::ui::*;
use netalp::diagnose::{Break, Path, State};
use netalp::{history, live, probe, speedtest, t, ts};

/// Number of checks in `diagnose::run_full`, for the ring before the first run.
const CHECKS: usize = 8;

#[component]
pub fn Dashboard() -> Element {
    let ui = use_ui();
    use_hook(move || {
        if ui.adapters.peek().is_none() {
            ui.load_adapters();
        }
    });
    rsx! {
        div { class: "board",
            div { class: "line", style: "height:266px;flex:none",
                Connection {}
                Health {}
            }
            div { class: "line", style: "flex:1",
                Traffic {}
                LastSpeed {}
                Week {}
            }
            div { class: "line", style: "height:152px;flex:none",
                Quick {}
                Attention {}
            }
        }
    }
}

/// Name of the adapter carrying traffic, once the adapters are read.
fn adapter_in_use(ui: Ui) -> Option<String> {
    let list = ui.adapters.read();
    let list = list.as_ref()?.as_ref().ok()?;
    list.iter().find(|a| a.in_use() && !a.is_virtual).or_else(|| list.iter().find(|a| a.in_use())).map(|a| a.name.clone())
}

/// Headline and explanation.
fn headline(path: Option<&Path>, problems: usize, adapter: Option<&str>, at: &str) -> (String, String) {
    let Some(p) = path else {
        let sub = match adapter {
            Some(a) => t!("Connected through {a}. Netalp tests the connection only when you ask.", "{a} üzerinden bağlı. Netalp bağlantıyı yalnızca siz isteyince test eder."),
            None => ts("Netalp tests the connection only when you ask.", "Netalp bağlantıyı yalnızca siz isteyince test eder.").to_string(),
        };
        return (ts("Ready to check.", "Kontrole hazır.").into(), sub);
    };
    let checked = t!("Checked at {at}.", "Son kontrol: {at}.");
    let (title, why) = match p.broken_at() {
        None if problems == 0 => (
            ts("Everything looks good.", "Her şey yolunda.").to_string(),
            p.adapter.as_ref().map(|a| t!("Connected through {a}.", "{a} üzerinden bağlısınız.")).unwrap_or_default(),
        ),
        None => (
            ts("Online, with something to fix.", "Bağlısınız, düzeltilecek bir şey var.").to_string(),
            if problems == 1 { ts("One check found a problem.", "Bir kontrol sorun buldu.").to_string() } else { t!("{problems} checks found a problem.", "{problems} kontrol sorun buldu.") },
        ),
        Some(Break::Adapter) => (
            ts("Not connected.", "Bağlı değilsiniz.").to_string(),
            ts("No adapter is connected. Check the cable or Wi-Fi.", "Bağlı bağdaştırıcı yok. Kabloyu veya Wi-Fi'ı kontrol edin.").to_string(),
        ),
        Some(Break::Router) => (
            ts("Can't reach the router.", "Modeme ulaşılamıyor.").to_string(),
            ts("The connection stops between this computer and the router.", "Bağlantı bu bilgisayarla modem arasında kesiliyor.").to_string(),
        ),
        Some(Break::Beyond) => (
            ts("No internet.", "İnternet yok.").to_string(),
            ts("The router answers, but the internet can't be reached.", "Modeme ulaşılıyor, internete çıkılamıyor.").to_string(),
        ),
    };
    (title, format!("{why} {checked}").trim().to_string())
}

/// The three legs of the way: (class, label).
fn legs(path: Option<&Path>) -> [(&'static str, String); 3] {
    let Some(p) = path else {
        return [("leg", String::new()), ("leg", String::new()), ("leg", String::new())];
    };
    let ms = |v: Option<f64>| v.map(probe::fmt_ms).unwrap_or_default();
    let cut = || ("leg cut", ts("cut off", "kesik").to_string());
    match p.broken_at() {
        None => [("leg on", ms(p.router)), ("leg on", ms(p.provider)), ("leg on", ms(p.internet))],
        Some(Break::Adapter | Break::Router) => [cut(), ("leg", String::new()), ("leg", String::new())],
        // The provider may answer while the internet behind it doesn't.
        Some(Break::Beyond) if p.provider.is_some() => [("leg on", ms(p.router)), ("leg on", ms(p.provider)), cut()],
        Some(Break::Beyond) => [("leg on", ms(p.router)), cut(), ("leg", String::new())],
    }
}

#[component]
fn Connection() -> Element {
    let ui = use_ui();
    let p = ui.pal();
    let busy = ui.busy.read().is_some() || (ui.checking)();
    let checking = (ui.checking)();
    let path = ui.path.read().clone();
    let problems = ui.checks.read().iter().flatten().filter(|c| c.state == State::Problem).count();
    let at = ui.checked_at.read().clone().unwrap_or_default();
    let (title, sub) = headline(path.as_ref(), problems, adapter_in_use(ui).as_deref(), &at);
    let (pill, word) = match &path {
        None => ("pill", ts("not checked", "kontrol edilmedi")),
        Some(p) if p.online => ("pill ok", ts("online", "çevrimiçi")),
        Some(_) => ("pill bad", ts("offline", "çevrimdışı")),
    };
    let online = path.as_ref().is_some_and(|p| p.online);
    let offline = path.is_some() && !online;
    let end = if online { "stop end" } else if offline { "stop cut" } else { "stop" };
    let [l1, l2, l3] = legs(path.as_ref());
    let again = path.is_some();
    rsx! {
        div { class: "tile", style: "flex:2.05;justify-content:space-between",
            div {
                div { class: "top",
                    span { class: "cap", {ts("Connection", "Bağlantı")} }
                    div { style: "display:flex;align-items:center;gap:8px",
                        span { class: pill, span { class: "dot" } "{word}" }
                        button { class: btn(if again { "btn sm" } else { "btn sm pri" }, busy), onclick: move |_| ui.run_checks(),
                            if checking { {ts("Checking…", "Kontrol ediliyor…")} } else if again { {ts("Check again", "Yeniden kontrol et")} } else { {ts("Check now", "Kontrol et")} }
                        }
                    }
                }
                div { class: "hero", "{title}" }
                div { class: "herosub", "{sub}" }
            }
            div { class: "way",
                Stop { class: "stop", icon: "pc", color: p.text, label: ts("This computer", "Bu bilgisayar") }
                Leg { class: l1.0, label: l1.1 }
                Stop { class: "stop", icon: "router", color: p.text, label: ts("Router", "Modem") }
                Leg { class: l2.0, label: l2.1 }
                Stop { class: "stop", icon: "tower", color: p.text, label: ts("Provider", "Sağlayıcı") }
                Leg { class: l3.0, label: l3.1 }
                Stop { class: end, icon: "globe", color: if online { p.on_hl } else if offline { p.bad } else { p.text }, label: ts("Internet", "İnternet") }
            }
        }
    }
}

#[component]
fn Stop(class: &'static str, icon: &'static str, color: &'static str, label: &'static str) -> Element {
    rsx! {
        div { class,
            div { class: "box", Icon { name: icon, color: color.to_string(), size: 21 } }
            span { "{label}" }
        }
    }
}

#[component]
fn Leg(class: &'static str, label: String) -> Element {
    rsx! {
        div { class,
            div { class: "ms", "{label}" }
            div { class: "rail" }
        }
    }
}

/// Arc `i` of `n` equal ones on a circle of radius `r` around (60, 60),
/// clockwise from the top, with a small gap.
fn arc(i: usize, n: usize, r: f64) -> String {
    let step = std::f64::consts::TAU / n as f64;
    let gap = 0.07;
    let at = |a: f64| (60.0 + r * a.sin(), 60.0 - r * a.cos());
    let (x0, y0) = at(i as f64 * step + gap);
    let (x1, y1) = at((i + 1) as f64 * step - gap);
    format!("M{x0:.2} {y0:.2} A{r} {r} 0 0 1 {x1:.2} {y1:.2}")
}

fn state_color(p: &Pal, s: State) -> &'static str {
    match s {
        State::Ok => p.ok,
        State::Problem => p.bad,
        State::Skipped => p.faint,
    }
}

#[component]
fn Health() -> Element {
    let ui = use_ui();
    let p = ui.pal();
    let checks = ui.checks.read().clone().unwrap_or_default();
    let done = !checks.is_empty();
    let n = if done { checks.len() } else { CHECKS };
    let good = checks.iter().filter(|c| c.state == State::Ok).count();
    let score = if done { format!("{good}/{n}") } else { "-".to_string() };
    // Problems first, then what was skipped, then the rest.
    let mut rows = checks.clone();
    rows.sort_by_key(|c| match c.state {
        State::Problem => 0,
        State::Skipped => 1,
        State::Ok => 2,
    });
    rsx! {
        div { class: "tile click", style: "flex:1;justify-content:space-between", onclick: move |_| ui.go(Page::Smart),
            span { class: "cap", {ts("Network health", "Ağ sağlığı")} }
            div { style: "display:flex;align-items:center;gap:18px",
                div { style: "width:120px;height:120px;position:relative;flex:none",
                    svg { width: "120", height: "120", view_box: "0 0 120 120", fill: "none",
                        for i in 0..n {
                            path { key: "{i}", d: arc(i, n, 52.0), stroke: checks.get(i).map(|c| state_color(&p, c.state)).unwrap_or(p.line), stroke_width: "11" }
                        }
                    }
                    div { style: "position:absolute;left:0;top:0;width:120px;height:120px;display:flex;align-items:center;justify-content:center;font-size:28px;font-weight:650;letter-spacing:-.02em", "{score}" }
                }
                div { style: "flex:1;min-width:0",
                    if done {
                        for (i, c) in rows.iter().take(5).enumerate() {
                            div { key: "{i}", class: "finding",
                                span { class: match c.state { State::Ok => "dot ok", State::Problem => "dot bad", State::Skipped => "dot skip" } }
                                span { class: "ell", "{c.title}" }
                            }
                        }
                    } else {
                        div { class: "note", {ts("Eight checks, from your adapter to the firewall.", "Bağdaştırıcıdan güvenlik duvarına sekiz kontrol.")} }
                    }
                }
            }
            span { class: "more", {ts("See the checks", "Kontrolleri gör")} }
        }
    }
}

/// SVG paths of a track in a 600×100 box: (area, download, upload).
fn curves(t: &Track) -> (String, String, String) {
    let n = t.hist.len();
    if n < 2 {
        return Default::default();
    }
    let top = live::nice_max(t.hist.iter().fold(0.0f64, |m, s| m.max(s.0).max(s.1)));
    let x = |i: usize| 600.0 - (n - 1 - i) as f64 * (600.0 / 59.0);
    let line = |sel: fn(&(f64, f64)) -> f64| -> String {
        t.hist.iter().enumerate().map(|(i, s)| format!("{}{:.1} {:.1}", if i == 0 { "M" } else { " L" }, x(i), 98.0 - (sel(s) / top).min(1.0) * 92.0)).collect()
    };
    let down = line(|s| s.0);
    (format!("{down} L600 100 L{:.1} 100 Z", x(0)), down, line(|s| s.1))
}

#[component]
fn Traffic() -> Element {
    let ui = use_ui();
    let p = ui.pal();
    let paused = use_signal(|| false);
    let (tracks, error) = use_tracks(paused);
    let list = live_adapters(ui);
    // The adapter in use; before the adapters are read, nothing.
    let used = if screenshot_mode() { Some("Ethernet".to_string()) } else { adapter_in_use(ui) };
    let key = list.iter().find(|a| Some(&a.0) == used.as_ref()).or(list.first()).map(|a| a.1.clone()).unwrap_or_default();
    let track = tracks.read().get(&key).cloned().unwrap_or_default();
    let now = track.hist.last().copied();
    let (area, down, up) = curves(&track);
    let fill = if (ui.dark)() { "rgba(61,139,255,0.16)" } else { "rgba(31,102,219,0.12)" };
    rsx! {
        div { class: "tile click", style: "flex:2.05;justify-content:space-between", onclick: move |_| ui.go(Page::Live),
            div { class: "top",
                span { class: "cap", {ts("Live traffic", "Canlı trafik")} }
                if let Some((rx, tx)) = now {
                    div { style: "display:flex;align-items:baseline;gap:16px",
                        span { class: "fig", "↓ {live::fmt_bps(rx)}" }
                        span { style: "font-size:15px;color:var(--muted)", "↑ {live::fmt_bps(tx)}" }
                    }
                }
            }
            if let Some(e) = error() {
                div { class: "note", "{e}" }
            } else if down.is_empty() {
                div { class: "note", {ts("Collecting the first readings…", "İlk ölçümler alınıyor…")} }
            } else {
                svg { view_box: "0 0 600 100", width: "100%", height: "104", preserve_aspect_ratio: "none",
                    path { d: "{area}", fill: "{fill}" }
                    path { d: "{up}", fill: "none", stroke: "{p.faint}", stroke_width: "1.5", stroke_dasharray: "4 3" }
                    path { d: "{down}", fill: "none", stroke: "{p.hl}", stroke_width: "2.5" }
                }
            }
        }
    }
}

/// "2026-12-22T21:05:00" → "22.12 21:05" (Turkish) or "12-22 21:05".
fn short_time(t: &str) -> String {
    let (Some(m), Some(d), Some(h)) = (t.get(5..7), t.get(8..10), t.get(11..16)) else { return t.to_string() };
    t!("{m}-{d} {h}", "{d}.{m} {h}")
}

#[component]
fn LastSpeed() -> Element {
    let ui = use_ui();
    let _ = ui.history_rev.read();
    // This session's test, else the last saved one.
    let state = ui.speed.read();
    let last = match &state.results {
        Some(r) => Some((r.download_bps(), r.upload_bps(), r.latency_ms(), state.at.clone().unwrap_or_default())),
        None => history::snapshot().speeds.iter().max_by(|a, b| a.t.cmp(&b.t)).map(|s| (s.down, s.up, s.latency, short_time(&s.t))),
    };
    let num = |v: Option<f64>| v.map(speedtest::fmt_mbps).unwrap_or_else(|| "-".into());
    rsx! {
        div { class: "tile click", style: "flex:1;justify-content:space-between", onclick: move |_| ui.go(Page::Speed),
            span { class: "cap", {ts("Last speed test", "Son hız testi")} }
            if let Some((down, up, ms, at)) = last {
                div {
                    div { class: "fig", "{num(down)} " span { class: "u", "Mbit/s" } }
                    div { class: "val", style: "margin-top:4px", "↑ {num(up)} Mbit/s" }
                    if let Some(ms) = ms {
                        div { class: "val", {t!("Latency {}", "Gecikme {}", speedtest::fmt_ms(ms))} }
                    }
                }
                span { class: "note", "{at}" }
            } else {
                span { class: "val", {ts("No test yet.", "Henüz test yok.")} }
                span { class: "more", {ts("Test the speed", "Hızı test et")} }
            }
        }
    }
}

#[component]
fn Week() -> Element {
    let ui = use_ui();
    let _ = ui.history_rev.read();
    let on = history::enabled();
    let days = history::snapshot().by_day(&history::day(6));
    let bars: Vec<u64> = (0..7).rev().map(|i| days.get(&history::day(i)).map(|v| v.0 + v.1).unwrap_or(0)).collect();
    let total: u64 = bars.iter().sum();
    let max = bars.iter().copied().max().unwrap_or(0).max(1);
    rsx! {
        div { class: "tile click", style: "flex:1;justify-content:space-between", onclick: move |_| ui.go(Page::Usage),
            span { class: "cap", {ts("Last 7 days", "Son 7 gün")} }
            if on {
                div { class: "fig", {live::fmt_bytes(total as f64)} }
                div { class: "minibars",
                    for (i, b) in bars.iter().enumerate() {
                        div { key: "{i}", class: if i == 6 { "now" } else { "" }, style: "height:{*b as f64 * 100.0 / max as f64:.0}%" }
                    }
                }
            } else {
                span { class: "val", {ts("Usage history is off.", "Kullanım geçmişi kapalı.")} }
                span { class: "more", {ts("See usage", "Kullanımı gör")} }
            }
        }
    }
}

#[component]
fn Quick() -> Element {
    let ui = use_ui();
    let p = ui.pal();
    let busy = ui.busy.read().is_some() || (ui.checking)();
    let links = [
        ("gauge", ts("Speed test", "Hız testi"), Page::Speed),
        ("globe", ts("Change DNS", "DNS değiştir"), Page::Dns),
        ("pulse", ts("Ping", "Ping"), Page::Ping),
    ];
    rsx! {
        div { class: "tile", style: "flex:1.55;gap:8px",
            span { class: "cap", {ts("Quick actions", "Hızlı işlemler")} }
            div { style: "display:flex;gap:10px;flex:1",
                button { class: btn("quick pri", busy),
                    onclick: move |_| {
                        ui.go(Page::Smart);
                        ui.run_checks();
                    },
                    Icon { name: "wrench", color: p.on_hl.to_string(), size: 20 }
                    {ts("Smart repair", "Akıllı onarım")}
                }
                for (icon, label, target) in links {
                    button { key: "{icon}", class: "quick", onclick: move |_| ui.go(target),
                        Icon { name: icon, color: p.hl.to_string(), size: 20 }
                        "{label}"
                    }
                }
            }
        }
    }
}

#[component]
fn Attention() -> Element {
    let ui = use_ui();
    let checks = ui.checks.read().clone();
    let bad: Vec<_> = checks.iter().flatten().filter(|c| c.state == State::Problem).cloned().collect();
    let more = bad.len().saturating_sub(2);
    rsx! {
        div { class: "tile", style: "flex:1;gap:4px",
            div { class: "top",
                span { class: "cap", {ts("Needs attention", "Bakılması gerekenler")} }
                if more > 0 {
                    span { class: "note", {t!("{more} more", "{more} tane daha")} }
                }
            }
            if checks.is_none() {
                div { class: "val", {ts("Nothing to show until the connection is checked.", "Bağlantı kontrol edilince burada görünür.")} }
            } else if bad.is_empty() {
                div { class: "val", {ts("No problems found.", "Sorun bulunmadı.")} }
            }
            for (i, c) in bad.into_iter().take(2).enumerate() {
                div { key: "{i}", class: "finding",
                    span { class: "dot bad" }
                    div { style: "flex:1;min-width:0",
                        div { class: "ell", b { "{c.title}" } }
                        div { class: "ell", style: "font-size:12px;color:var(--muted)", "{c.detail}" }
                    }
                    button { class: "btn sm", onclick: move |_| ui.go(Page::Smart), {ts("Review", "İncele")} }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legs_follow_the_break() {
        let mut p = Path { adapter: Some("Ethernet".into()), ..Default::default() };
        assert_eq!(legs(Some(&p)).map(|l| l.0), ["leg cut", "leg", "leg"]);
        p.router = Some(1.0);
        assert_eq!(legs(Some(&p)).map(|l| l.0), ["leg on", "leg cut", "leg"]);
        p.provider = Some(8.0);
        assert_eq!(legs(Some(&p)).map(|l| l.0), ["leg on", "leg on", "leg cut"]);
        p.online = true;
        assert_eq!(legs(Some(&p)).map(|l| l.0), ["leg on"; 3]);
        assert_eq!(legs(None).map(|l| l.0), ["leg"; 3]);
    }

    #[test]
    fn times_are_short() {
        assert!(short_time("2026-12-22T21:05:00").ends_with("21:05"));
        assert_eq!(short_time("bad"), "bad");
    }
}
