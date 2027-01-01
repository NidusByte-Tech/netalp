//! App state, the window shell (title bar with navigation, section tabs, page area) and the
//! background job runner shared by all pages.

use netalp::history::Kind as HistKind;
use crate::icons::{Emblem, Glyph, Icon, Wordmark};
use crate::pages;
use crate::shell::WindowCtl;
use crate::style::CSS;
use crate::worker;
use netalp::backup::{self, NetworkBackup};
use netalp::diagnose::{Check, Kind};
use netalp::repair::Snapshot;
use netalp::settings::ThemeChoice;
use netalp::adapters::Adapter;
use netalp::wifi::WifiScan;
use netalp::{i18n, t, ts, Action, Lang};
use crate::ui::*;
// State-level work outlives the page that started it: with the plain `spawn`,
// leaving the page would cancel the task and leave the app busy for good.
use dioxus_core::spawn_forever as spawn;
use std::time::Duration;

// ------------------------------------------------------------------ pages

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Overview,
    Smart,
    Report,
    Speed,
    Ping,
    Bench,
    Privacy,
    Live,
    Apps,
    Usage,
    History,
    Wifi,
    Ethernet,
    Devices,
    Adapters,
    Dns,
    Proxy,
    Hosts,
    Firewall,
    Profiles,
    Activity,
    Settings,
    About,
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::Overview => ts("Dashboard", "Pano"),
            Page::Smart => ts("Smart repair", "Akıllı onarım"),
            Page::Report => ts("Network report", "Ağ raporu"),
            Page::Speed => ts("Speed test", "Hız testi"),
            Page::Ping => ts("Ping & traceroute", "Ping ve izleme"),
            Page::Bench => ts("DNS benchmark", "DNS karşılaştırma"),
            Page::Privacy => ts("Privacy check", "Gizlilik kontrolü"),
            Page::Live => ts("Live monitor", "Canlı izleme"),
            Page::Apps => ts("Apps & connections", "Uygulamalar"),
            Page::Usage => ts("Usage", "Kullanım"),
            Page::History => ts("History", "Geçmiş"),
            Page::Wifi => "Wi-Fi",
            Page::Ethernet => "Ethernet",
            Page::Devices => ts("Local devices", "Yerel cihazlar"),
            Page::Adapters => ts("Adapters", "Bağdaştırıcılar"),
            Page::Dns => "DNS",
            Page::Proxy => "Proxy",
            Page::Hosts => ts("Hosts file", "Hosts dosyası"),
            Page::Firewall => ts("Firewall", "Güvenlik duvarı"),
            Page::Profiles => ts("Profiles", "Profiller"),
            Page::Activity => ts("Activity", "Etkinlik"),
            Page::Settings => ts("Settings", "Ayarlar"),
            Page::About => ts("About", "Hakkında"),
        }
    }

    /// Debug builds: `NETALP_DEV_PAGE=<key>` opens this page first.
    pub fn from_key(k: &str) -> Option<Page> {
        Some(match k {
            "overview" => Page::Overview,
            "smart" | "repair" => Page::Smart,
            "report" => Page::Report,
            "speed" => Page::Speed,
            "ping" => Page::Ping,
            "bench" => Page::Bench,
            "privacy" => Page::Privacy,
            "live" => Page::Live,
            "apps" => Page::Apps,
            "usage" => Page::Usage,
            "history" => Page::History,
            "wifi" => Page::Wifi,
            "ethernet" => Page::Ethernet,
            "devices" => Page::Devices,
            "adapters" => Page::Adapters,
            "dns" => Page::Dns,
            "proxy" => Page::Proxy,
            "hosts" => Page::Hosts,
            "firewall" => Page::Firewall,
            "profiles" => Page::Profiles,
            "activity" | "log" => Page::Activity,
            "settings" => Page::Settings,
            "about" => Page::About,
            _ => return None,
        })
    }
}

/// Sections in the title bar: English and Turkish label, pages. The pages of
/// an open section are shown as tabs.
pub struct Group {
    pub en: &'static str,
    pub tr: &'static str,
    pub pages: &'static [Page],
}

pub const GROUPS: [Group; 6] = [
    Group { en: "Dashboard", tr: "Pano", pages: &[Page::Overview] },
    Group { en: "Repair", tr: "Onarım", pages: &[Page::Smart, Page::Report] },
    Group { en: "Tests", tr: "Testler", pages: &[Page::Speed, Page::Ping, Page::Bench, Page::Privacy] },
    Group { en: "Monitor", tr: "İzleme", pages: &[Page::Live, Page::Apps, Page::Usage, Page::History] },
    Group { en: "Networks", tr: "Ağlar", pages: &[Page::Wifi, Page::Ethernet, Page::Devices] },
    Group {
        en: "Configure",
        tr: "Yapılandırma",
        pages: &[Page::Adapters, Page::Dns, Page::Proxy, Page::Hosts, Page::Firewall, Page::Profiles],
    },
];

// ------------------------------------------------------------------ state

#[derive(Clone, PartialEq)]
pub struct LogEntry {
    pub time: String,
    pub title: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Clone, PartialEq)]
pub struct Toast {
    pub id: u64,
    pub ok: bool,
    pub text: String,
}

/// Internet speed test (Tests › Speed test).
#[derive(Clone, PartialEq, Default)]
pub struct SpeedState {
    pub running: bool,
    /// Results so far while a test runs.
    pub live: Option<netalp::speedtest::Results>,
    /// The last finished test.
    pub results: Option<netalp::speedtest::Results>,
    pub error: Option<String>,
    pub at: Option<String>,
}

/// DNS benchmark (Tests › DNS benchmark).
#[derive(Clone, PartialEq, Default)]
pub struct BenchState {
    pub running: bool,
    pub done: usize,
    pub total: usize,
    /// Ranked results of the last finished run.
    pub results: Option<Vec<netalp::dnsbench::Outcome>>,
    pub error: Option<String>,
    pub at: Option<String>,
}

/// Ping / traceroute results (Tests › Ping & traceroute). One test runs at a time.
#[derive(Clone, PartialEq, Default)]
pub struct ProbeState {
    /// The test that is running.
    pub running: Option<ProbeKind>,
    pub ping: Option<ProbeRun>,
    pub trace: Option<ProbeRun>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProbeKind {
    Ping,
    Trace,
}

#[derive(Clone, PartialEq, Default)]
pub struct ProbeRun {
    pub target: String,
    pub ip: Option<std::net::IpAddr>,
    /// Ping: planned count; `replies` fills up as answers arrive.
    pub count: usize,
    pub replies: Vec<Option<f64>>,
    pub hops: Vec<netalp::probe::Hop>,
    pub error: Option<String>,
    pub done: bool,
    pub at: String,
}

#[derive(Clone, PartialEq)]
pub enum WifiState {
    Idle,
    Scanning,
    NoAdapter,
    Error(String),
    Ready(Box<WifiScan>),
}

/// Colours for SVG icons (SVG attributes can't read CSS variables).
#[derive(Clone, Copy, PartialEq)]
pub struct Pal {
    pub text: &'static str,
    pub muted: &'static str,
    pub faint: &'static str,
    pub panel: &'static str,
    pub line: &'static str,
    /// Accent for lines and links.
    pub hl: &'static str,
    /// Text and icons on an accent fill.
    pub on_hl: &'static str,
    pub ok: &'static str,
    pub warn: &'static str,
    pub bad: &'static str,
}

const LIGHT: Pal = Pal { text: "#072043", muted: "#3F5270", faint: "#55667F", panel: "#F6F8FB", line: "#CBD4E0", hl: "#1F66DB", on_hl: "#FFFFFF", ok: "#11875A", warn: "#A86A00", bad: "#C73545" };
const DARK: Pal = Pal { text: "#EDF1F7", muted: "#AEB9C9", faint: "#8F9BAD", panel: "#111A27", line: "#26344A", hl: "#3D8BFF", on_hl: "#FFFFFF", ok: "#3FCF8E", warn: "#F2B84B", bad: "#F0616D" };

/// Shared app state. Every field is a signal, so the struct is `Copy`.
#[derive(Clone, Copy)]
pub struct Ui {
    pub page: Signal<Page>,
    /// The page search is open.
    pub search: Signal<bool>,
    pub theme: Signal<ThemeChoice>,
    pub lang: Signal<Lang>,
    pub dark: Signal<bool>,
    /// Title of the running job; one job at a time.
    pub busy: Signal<Option<String>>,
    pub log: Signal<Vec<LogEntry>>,
    pub toast: Signal<Option<Toast>>,
    /// Current DNS/proxy configuration (None until read; Err if unreadable).
    pub current: Signal<Option<Result<NetworkBackup, String>>>,
    /// Saved original settings.
    pub backup: Signal<Option<NetworkBackup>>,
    pub checks: Signal<Option<Vec<Check>>>,
    /// The way to the internet, measured with the last checks.
    pub path: Signal<Option<netalp::diagnose::Path>>,
    pub checking: Signal<bool>,
    pub checked_at: Signal<Option<String>>,
    pub report: Signal<Option<Result<String, String>>>,
    pub report_at: Signal<Option<String>>,
    pub wifi: Signal<WifiState>,
    pub wifi_at: Signal<Option<String>>,
    /// Network adapters (Configure › Adapters); None until first read.
    pub adapters: Signal<Option<Result<Vec<Adapter>, String>>>,
    pub adapters_loading: Signal<bool>,
    pub adapters_at: Signal<Option<String>>,
    /// Local devices (Networks › Local devices); None until first read.
    pub devices: Signal<Option<Result<netalp::devices::Lan, String>>>,
    pub devices_loading: Signal<bool>,
    pub devices_at: Signal<Option<String>>,
    /// Wired adapters (Networks › Ethernet).
    pub ethernet: Signal<Option<Result<Vec<netalp::ethernet::Link>, String>>>,
    pub ethernet_loading: Signal<bool>,
    pub ethernet_at: Signal<Option<String>>,
    /// Counter changes of the last 10-second watch: (adapter name, change).
    pub ethernet_watch: Signal<Option<(String, netalp::ethernet::Counters)>>,
    pub ethernet_watching: Signal<bool>,
    /// Bumped when the saved history changes (Usage, History pages).
    pub history_rev: Signal<u64>,
    pub probe: Signal<ProbeState>,
    /// Bumped after a hosts file save or restore, so the page reads it again.
    pub hosts_rev: Signal<u64>,
    pub bench: Signal<BenchState>,
    pub speed: Signal<SpeedState>,
    speed_cancel: Signal<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>,
    bench_cancel: Signal<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>,
    probe_cancel: Signal<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>,
    toast_seq: Signal<u64>,
}

/// Debug builds only: true when the environment variable is "1".
pub fn dev_flag(name: &str) -> bool {
    cfg!(debug_assertions) && std::env::var(name).is_ok_and(|v| v == "1")
}

/// Debug builds only: `NETALP_DEV_SCREENSHOT=1` shows sample data everywhere
/// so screenshots never contain real network details.
pub fn screenshot_mode() -> bool {
    dev_flag("NETALP_DEV_SCREENSHOT")
}

fn dev_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|_| cfg!(debug_assertions))
}

pub fn now() -> String {
    chrono::Local::now().format("%H:%M").to_string()
}

/// Removes emoji variation selectors some fonts can't render.
pub fn clean(s: &str) -> String {
    s.replace('\u{fe0f}', "")
}

/// Uses the app state in a component and re-renders it when the language changes.
pub fn use_ui() -> Ui {
    let ui = use_context::<Ui>();
    let _ = ui.lang.read();
    let _ = ui.dark.read();
    ui
}

impl Ui {
    pub fn pal(&self) -> Pal {
        if *self.dark.peek() {
            DARK
        } else {
            LIGHT
        }
    }

    pub fn go(mut self, p: Page) {
        self.page.set(p);
    }

    pub fn is_busy(&self) -> bool {
        self.busy.peek().is_some() || *self.checking.peek()
    }

    pub fn notify(mut self, ok: bool, text: String) {
        let id = *self.toast_seq.peek() + 1;
        self.toast_seq.set(id);
        self.toast.set(Some(Toast { id, ok, text }));
        // What went wrong takes longer to read.
        let secs = if ok { 6 } else { 12 };
        spawn(async move {
            worker::sleep(Duration::from_secs(secs)).await;
            if self.toast.peek().as_ref().is_some_and(|t| t.id == id) {
                self.toast.set(None);
            }
        });
    }

    /// Adds to the Activity log, and to the saved history when it is on.
    pub fn push_log(mut self, kind: HistKind, title: String, ok: bool, detail: String) {
        let detail = clean(&detail);
        if kind != HistKind::Private && netalp::history::enabled() {
            let (t, d) = (title.clone(), detail.clone());
            spawn(async move {
                let _ = worker::blocking(move || netalp::history::add_event(kind, &t, ok, &d)).await;
                *self.history_rev.write() += 1;
            });
        }
        self.log.write().push(LogEntry { time: now(), title, ok, detail });
    }

    /// Turns saved history on or off (off deletes it).
    pub fn set_history(mut self, on: bool) {
        spawn(async move {
            let _ = worker::blocking(move || {
                netalp::history::set_enabled(on);
                netalp::history::start_recording();
            })
            .await;
            *self.history_rev.write() += 1;
        });
    }

    pub fn clear_history(mut self) {
        spawn(async move {
            let _ = worker::blocking(netalp::history::clear).await;
            *self.history_rev.write() += 1;
        });
    }

    /// Runs blocking work as the one current job: logs it, shows a toast and
    /// re-reads the network settings afterwards.
    pub fn job<F>(mut self, title: String, work: F)
    where
        F: FnOnce() -> Result<String, String> + Send + 'static,
    {
        if self.is_busy() {
            return;
        }
        self.busy.set(Some(title.clone()));
        spawn(async move {
            let result = worker::blocking(work).await.and_then(|r| r);
            self.busy.set(None);
            let ok = result.is_ok();
            let text = match &result {
                Ok(_) => t!("{title}: done.", "{title} tamamlandı."),
                Err(e) => match reason(e) {
                    Some(why) => format!("{title}: {why}"),
                    None => t!("{title} failed.", "{title} başarısız oldu."),
                },
            };
            self.push_log(HistKind::Repair, title, ok, result.unwrap_or_else(|e| e));
            self.notify(ok, text);
            self.refresh_current();
        });
    }

    /// Runs a library action as a job.
    pub fn run(self, action: Action) {
        self.job(action.title(), move || {
            if screenshot_mode() {
                return Ok(String::new());
            }
            action.run().map_err(|e| format!("{e:#}"))
        });
    }

    /// Fixes the problems the checks found, or only the one of kind `only`,
    /// and shows the checks made afterwards.
    pub fn repair(mut self, only: Option<Kind>) {
        let Some(before) = self.checks.peek().clone() else { return };
        if self.is_busy() {
            return;
        }
        self.busy.set(Some(ts("Repairing and checking…", "Onarılıyor ve kontrol ediliyor…").to_string()));
        spawn(async move {
            let got = worker::blocking(move || if screenshot_mode() { sample_repair(&before) } else { netalp::repair::run(&before, only) }).await;
            self.busy.set(None);
            let title = ts("Smart repair", "Akıllı onarım").to_string();
            match got {
                Ok(report) => {
                    self.push_log(HistKind::Repair, title, report.ok(), report.log());
                    self.notify(report.ok(), report.summary());
                    if let Some(after) = report.after {
                        self.show_checks(after);
                    }
                }
                Err(e) => {
                    self.notify(false, t!("{title} failed.", "{title} başarısız oldu."));
                    self.push_log(HistKind::Repair, title, false, e);
                }
            }
            self.backup.set(if screenshot_mode() { Some(sample_settings()) } else { backup::load() });
        });
    }

    fn show_checks(mut self, s: Snapshot) {
        self.current.set(Some(s.settings));
        self.checks.set(Some(s.checks));
        self.path.set(Some(s.path));
        self.checked_at.set(Some(now()));
    }

    /// Re-reads the current DNS/proxy settings and the saved backup.
    pub fn refresh_current(mut self) {
        self.backup.set(if screenshot_mode() { Some(sample_settings()) } else { backup::load() });
        spawn(async move {
            let got = worker::blocking(|| {
                if screenshot_mode() {
                    return Ok(sample_settings());
                }
                backup::capture().map_err(|e| format!("{e:#}"))
            })
            .await
            .and_then(|r| r);
            self.current.set(Some(got));
        });
    }

    /// Runs the smart-repair checks.
    pub fn run_checks(mut self) {
        if self.is_busy() {
            return;
        }
        self.checking.set(true);
        spawn(async move {
            let got = worker::blocking(|| {
                if screenshot_mode() {
                    return Snapshot { settings: Ok(sample_settings()), checks: sample_checks(), path: sample_path() };
                }
                netalp::repair::look()
            })
            .await;
            self.checking.set(false);
            match got {
                Ok(s) => {
                    let problems = s.checks.iter().filter(|c| c.state == netalp::diagnose::State::Problem).count();
                    let detail = s.checks.iter().map(|c| format!("{:?}  {}: {}", c.state, c.title, c.detail)).collect::<Vec<_>>().join("\n");
                    self.push_log(HistKind::Test, t!("Smart repair checks: {problems} problems", "Akıllı onarım kontrolleri: {problems} sorun"), true, detail);
                    self.show_checks(s);
                }
                Err(e) => self.push_log(HistKind::Test, ts("Smart repair checks", "Akıllı onarım kontrolleri").into(), false, e),
            }
        });
    }

    pub fn load_report(mut self) {
        spawn(async move {
            self.report.set(None);
            let got = worker::blocking(|| {
                if screenshot_mode() {
                    return Ok(sample_report());
                }
                Action::Status.run().map_err(|e| format!("{e:#}"))
            })
            .await
            .and_then(|r| r);
            self.report.set(Some(got.map(|s| clean(&s)).map_err(|e| clean(&e))));
            self.report_at.set(Some(now()));
        });
    }

    pub fn scan_wifi(mut self) {
        if matches!(*self.wifi.peek(), WifiState::Scanning) {
            return;
        }
        self.wifi.set(WifiState::Scanning);
        spawn(async move {
            let demo = dev_flag("NETALP_DEV_WIFI_DEMO") || screenshot_mode();
            let got = worker::blocking(move || {
                if demo {
                    std::thread::sleep(Duration::from_millis(600));
                    return Ok(Some(netalp::wifi::demo_scan()));
                }
                netalp::wifi::scan().map_err(|e| format!("{e:#}"))
            })
            .await
            .and_then(|r| r);
            let title = ts("Wi-Fi scan", "Wi-Fi taraması").to_string();
            let state = match got {
                Ok(Some(scan)) => {
                    let rec = netalp::wifi::recommend(&scan);
                    self.push_log(HistKind::Private, title, true, netalp::wifi::report(&scan, &rec));
                    WifiState::Ready(Box::new(scan))
                }
                Ok(None) => {
                    self.push_log(HistKind::Private, title, true, ts("No Wi-Fi adapter found on this device.", "Bu cihazda Wi-Fi bağdaştırıcısı bulunamadı.").into());
                    WifiState::NoAdapter
                }
                Err(e) => {
                    let e = clean(&e);
                    self.push_log(HistKind::Private, title, false, e.clone());
                    WifiState::Error(e)
                }
            };
            self.wifi.set(state);
            self.wifi_at.set(Some(now()));
        });
    }

    /// Reads the network adapters again (read-only; nothing is logged).
    pub fn load_adapters(mut self) {
        if *self.adapters_loading.peek() {
            return;
        }
        self.adapters_loading.set(true);
        spawn(async move {
            let demo = screenshot_mode();
            let got = worker::blocking(move || {
                if demo {
                    return Ok(netalp::adapters::demo());
                }
                netalp::adapters::read().map_err(|e| format!("{e:#}"))
            })
            .await
            .and_then(|r| r)
            .map_err(|e| clean(&e));
            self.adapters.set(Some(got));
            self.adapters_at.set(Some(now()));
            self.adapters_loading.set(false);
        });
    }

    /// Starts a ping or traceroute to `target` (`count` pings). Packets go only
    /// to that host. Results stream into `probe` while the test runs.
    pub fn start_probe(mut self, kind: ProbeKind, target: String, count: usize) {
        use std::sync::atomic::AtomicBool;
        use std::sync::{Arc, Mutex};
        if self.probe.peek().running.is_some() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.probe_cancel.set(Some(cancel.clone()));
        let run = ProbeRun { target: target.trim().to_string(), count, at: now(), ..Default::default() };
        let shared = Arc::new(Mutex::new(run.clone()));
        {
            let mut p = self.probe.write();
            p.running = Some(kind);
            match kind {
                ProbeKind::Ping => p.ping = Some(run),
                ProbeKind::Trace => p.trace = Some(run),
            }
        }
        let theirs = shared.clone();
        let demo = screenshot_mode();
        std::thread::spawn(move || {
            let set = |f: &mut dyn FnMut(&mut ProbeRun)| f(&mut theirs.lock().unwrap_or_else(|e| e.into_inner()));
            let target = theirs.lock().unwrap_or_else(|e| e.into_inner()).target.clone();
            let res = (|| -> Result<(), String> {
                let ip = if demo { std::net::IpAddr::from([1, 1, 1, 1]) } else { netalp::probe::resolve(&target).map_err(|e| format!("{e:#}"))? };
                set(&mut |r| r.ip = Some(ip));
                if demo {
                    demo_probe(kind, count, &cancel, &mut |r| set(&mut |run| *run = ProbeRun { target: run.target.clone(), ip: run.ip, count: run.count, at: run.at.clone(), ..r.clone() }));
                    return Ok(());
                }
                match kind {
                    ProbeKind::Ping => netalp::probe::ping(ip, count, &cancel, &mut |_, reply| set(&mut |r| r.replies.push(reply))),
                    ProbeKind::Trace => netalp::probe::trace(ip, &cancel, &mut |hop| set(&mut |r| r.hops.push(hop.clone()))),
                }
                .map_err(|e| format!("{e:#}"))
            })();
            set(&mut |r| {
                r.error = res.clone().err();
                r.done = true;
            });
        });
        spawn(async move {
            loop {
                worker::sleep(Duration::from_millis(150)).await;
                let snap = shared.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let done = snap.done;
                {
                    let mut p = self.probe.write();
                    match kind {
                        ProbeKind::Ping => p.ping = Some(snap.clone()),
                        ProbeKind::Trace => p.trace = Some(snap.clone()),
                    }
                    if done {
                        p.running = None;
                    }
                }
                if done {
                    self.probe_cancel.set(None);
                    let (title, ok, text) = probe_log(kind, &snap);
                    self.push_log(HistKind::Test, title, ok, text);
                    break;
                }
            }
        });
    }

    /// Runs the DNS benchmark against the current DNS server and the
    /// providers Netalp can switch to. Only DNS lookups of popular names are sent.
    pub fn start_bench(mut self) {
        use std::sync::atomic::AtomicBool;
        use std::sync::{Arc, Mutex};
        if self.bench.peek().running {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.bench_cancel.set(Some(cancel.clone()));
        self.bench.with_mut(|b| {
            b.running = true;
            b.done = 0;
            b.total = 0;
            b.error = None;
        });
        // (done, total, finished result)
        type Shared = (usize, usize, Option<Result<Vec<netalp::dnsbench::Outcome>, String>>);
        let shared: Arc<Mutex<Shared>> = Arc::new(Mutex::new((0, 0, None)));
        let theirs = shared.clone();
        let demo = screenshot_mode();
        std::thread::spawn(move || {
            let lock = || theirs.lock().unwrap_or_else(|e| e.into_inner());
            let res = if demo {
                let total = 120;
                for i in 1..=total {
                    *lock() = (i, total, None);
                    std::thread::sleep(Duration::from_millis(5));
                }
                Ok(netalp::dnsbench::demo())
            } else {
                let servers = netalp::dnsbench::servers(&netalp::dnsbench::current_dns());
                netalp::dnsbench::run(&servers, &cancel, &mut |d, t| {
                    let mut g = lock();
                    g.0 = d;
                    g.1 = t;
                })
                .map(|mut v| {
                    netalp::dnsbench::rank(&mut v);
                    v
                })
                .map_err(|e| format!("{e:#}"))
            };
            lock().2 = Some(res);
        });
        spawn(async move {
            loop {
                worker::sleep(Duration::from_millis(150)).await;
                let (done, total, finished) = shared.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let stopped = self.bench_cancel.peek().as_ref().is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed));
                match finished {
                    None => self.bench.with_mut(|b| {
                        b.done = done;
                        b.total = total;
                    }),
                    Some(res) => {
                        self.bench_cancel.set(None);
                        let title = ts("DNS benchmark", "DNS karşılaştırma").to_string();
                        match res {
                            Ok(_) if stopped => self.bench.with_mut(|b| b.running = false),
                            Ok(v) => {
                                self.push_log(HistKind::Test, title, true, netalp::dnsbench::report(&v));
                                self.bench.with_mut(|b| {
                                    b.running = false;
                                    b.results = Some(v);
                                    b.at = Some(now());
                                });
                            }
                            Err(e) => {
                                let e = clean(&e);
                                self.push_log(HistKind::Test, title, false, e.clone());
                                self.bench.with_mut(|b| {
                                    b.running = false;
                                    b.error = Some(e);
                                });
                            }
                        }
                        break;
                    }
                }
            }
        });
    }

    /// Runs the speed test against Cloudflare (speed.cloudflare.com) through
    /// the system curl. Only test traffic is sent; results stay here.
    pub fn start_speed(mut self) {
        use netalp::speedtest::Results;
        use std::sync::atomic::AtomicBool;
        use std::sync::{Arc, Mutex};
        if self.speed.peek().running {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.speed_cancel.set(Some(cancel.clone()));
        self.speed.with_mut(|s| {
            s.running = true;
            s.live = Some(Results::default());
            s.error = None;
        });
        // (results so far, finished result)
        type Shared = (Results, Option<Result<Results, String>>);
        let shared: Arc<Mutex<Shared>> = Arc::new(Mutex::new((Results::default(), None)));
        let theirs = shared.clone();
        let demo = screenshot_mode();
        std::thread::spawn(move || {
            let lock = || theirs.lock().unwrap_or_else(|e| e.into_inner());
            let res = if demo {
                demo_speed(&cancel, &mut |r| lock().0 = r.clone());
                Ok(netalp::speedtest::demo())
            } else {
                let res = netalp::speedtest::run(&cancel, &mut |r| lock().0 = r.clone()).map_err(|e| format!("{e:#}"));
                if let (Ok(r), false) = (res.as_ref(), cancel.load(std::sync::atomic::Ordering::Relaxed)) {
                    netalp::speedtest::save_to_history(r);
                }
                res
            };
            lock().1 = Some(res);
        });
        spawn(async move {
            loop {
                worker::sleep(Duration::from_millis(150)).await;
                let (live, finished) = shared.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let stopped = self.speed_cancel.peek().as_ref().is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed));
                match finished {
                    None => self.speed.with_mut(|s| s.live = Some(live)),
                    Some(res) => {
                        self.speed_cancel.set(None);
                        let title = ts("Speed test", "Hız testi").to_string();
                        match res {
                            Ok(_) if stopped => self.speed.with_mut(|s| {
                                s.running = false;
                                s.live = None;
                            }),
                            Ok(r) => {
                                self.push_log(HistKind::Test, title, true, netalp::speedtest::report(&r));
                                *self.history_rev.write() += 1;
                                self.speed.with_mut(|s| {
                                    s.running = false;
                                    s.live = None;
                                    s.results = Some(r);
                                    s.at = Some(now());
                                });
                            }
                            Err(e) => {
                                let e = clean(&e);
                                self.push_log(HistKind::Test, title, false, e.clone());
                                self.speed.with_mut(|s| {
                                    s.running = false;
                                    s.live = None;
                                    s.error = Some(e);
                                });
                            }
                        }
                        break;
                    }
                }
            }
        });
    }

    /// Stops the speed test; the previous results stay.
    pub fn stop_speed(self) {
        if let Some(c) = self.speed_cancel.peek().as_ref() {
            c.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Stops the DNS benchmark; the previous results stay.
    pub fn stop_bench(self) {
        if let Some(c) = self.bench_cancel.peek().as_ref() {
            c.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Writes the hosts file (original copied first), then flushes the DNS
    /// cache so the change takes effect.
    pub fn save_hosts(mut self, content: String, restore: bool) {
        if screenshot_mode() {
            return;
        }
        let title = if restore { ts("Restore the original hosts file", "Özgün hosts dosyasını geri yükle") } else { ts("Save the hosts file", "Hosts dosyasını kaydet") };
        if self.is_busy() {
            return;
        }
        self.busy.set(Some(title.to_string()));
        spawn(async move {
            let result = worker::blocking(move || -> Result<String, String> {
                let path = netalp::hosts::path();
                if restore {
                    netalp::hosts::restore_original(&path)
                } else {
                    netalp::hosts::save(&path, &content)
                }
                .map_err(|e| format!("{e:#}"))?;
                let flush = netalp::platform::flush_dns().unwrap_or_else(|e| format!("{e:#}"));
                Ok(format!("{}\n{flush}", path.display()))
            })
            .await
            .and_then(|r| r);
            self.busy.set(None);
            let ok = result.is_ok();
            self.push_log(HistKind::Repair, title.to_string(), ok, result.unwrap_or_else(|e| e));
            self.notify(ok, if ok { t!("{title}: done.", "{title} tamamlandı.") } else { t!("{title} failed.", "{title} başarısız oldu.") });
            *self.hosts_rev.write() += 1;
        });
    }

    /// Stops the running ping or traceroute (results so far are kept).
    pub fn stop_probe(self) {
        if let Some(c) = self.probe_cancel.peek().as_ref() {
            c.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Reads the neighbor table and asks the router for names (read-only).
    pub fn load_devices(mut self) {
        if *self.devices_loading.peek() {
            return;
        }
        self.devices_loading.set(true);
        spawn(async move {
            let demo = screenshot_mode();
            let got = worker::blocking(move || {
                if demo {
                    return Ok(netalp::devices::demo());
                }
                netalp::devices::scan().map_err(|e| format!("{e:#}"))
            })
            .await
            .and_then(|r| r)
            .map_err(|e| clean(&e));
            self.devices.set(Some(got));
            self.devices_at.set(Some(now()));
            self.devices_loading.set(false);
        });
    }

    /// Saves the user's name for a device (None: back to the router's name)
    /// and shows it. True if that worked.
    pub fn name_device(mut self, mac: &str, name: Option<String>) -> bool {
        if !screenshot_mode() {
            if let Err(e) = netalp::devices::set_name(mac, name.as_deref()) {
                self.notify(false, format!("{e:#}"));
                return false;
            }
        }
        if let Some(Ok(lan)) = self.devices.write().as_mut() {
            lan.apply_name(mac, name.as_deref());
        }
        true
    }

    /// Reads the wired adapters (read-only). A new read drops the last watch.
    pub fn load_ethernet(mut self) {
        if *self.ethernet_loading.peek() || *self.ethernet_watching.peek() {
            return;
        }
        self.ethernet_loading.set(true);
        spawn(async move {
            let got = read_ethernet().await;
            self.ethernet.set(Some(got));
            self.ethernet_watch.set(None);
            self.ethernet_at.set(Some(now()));
            self.ethernet_loading.set(false);
        });
    }

    /// Reads the counters of `name` twice, 10 seconds apart.
    pub fn watch_ethernet(mut self, name: String) {
        if *self.ethernet_watching.peek() {
            return;
        }
        self.ethernet_watching.set(true);
        self.ethernet_watch.set(None);
        spawn(async move {
            let before = read_ethernet().await;
            worker::sleep(Duration::from_secs(if screenshot_mode() { 1 } else { 10 })).await;
            let after = read_ethernet().await;
            let find = |r: &Result<Vec<netalp::ethernet::Link>, String>| r.as_ref().ok().and_then(|v| v.iter().find(|l| l.name == name).cloned());
            if let (Some(b), Some(a)) = (find(&before), find(&after)) {
                let diff = a.counters.since(&b.counters);
                self.push_log(HistKind::Test, ts("Ethernet check", "Ethernet kontrolü").to_string(), true, netalp::ethernet::report(&a, Some(&diff)));
                self.ethernet_watch.set(Some((name, diff)));
            }
            self.ethernet.set(Some(after));
            self.ethernet_at.set(Some(now()));
            self.ethernet_watching.set(false);
        });
    }

    pub fn copy(self, text: String) {
        let ok = arboard::Clipboard::new().and_then(|mut c| c.set_text(text)).is_ok();
        self.notify(ok, if ok { ts("Copied.", "Kopyalandı.").into() } else { ts("Couldn't copy.", "Kopyalanamadı.").into() });
    }

    pub fn open(self, url: &'static str) {
        if let Err(e) = netalp::open_url(url) {
            self.notify(false, format!("{e:#}"));
        }
    }

    pub fn set_lang(mut self, l: Lang) {
        i18n::set_lang(l);
        i18n::save(l);
        self.lang.set(l);
    }

    pub fn set_theme(mut self, choice: ThemeChoice, system_dark: bool) {
        choice.save();
        self.theme.set(choice);
        self.dark.set(resolve_dark(choice, system_dark));
    }
}

fn resolve_dark(choice: ThemeChoice, system_dark: bool) -> bool {
    match choice {
        ThemeChoice::Dark => true,
        ThemeChoice::Light => false,
        ThemeChoice::System => system_dark,
    }
}

// ------------------------------------------------------------------ sample data (screenshots)

async fn read_ethernet() -> Result<Vec<netalp::ethernet::Link>, String> {
    let demo = screenshot_mode();
    worker::blocking(move || {
        if demo {
            let mut v = netalp::ethernet::demo();
            // Let a watch see some traffic.
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            v[0].counters.rx_packets += t % 100_000 * 12;
            v[0].counters.tx_packets += t % 100_000 * 9;
            return Ok(v);
        }
        netalp::ethernet::read().map_err(|e| format!("{e:#}"))
    })
    .await
    .and_then(|r| r)
    .map_err(|e| clean(&e))
}

/// Activity log entry for a finished ping / traceroute.
fn probe_log(kind: ProbeKind, r: &ProbeRun) -> (String, bool, String) {
    let title = match kind {
        ProbeKind::Ping => t!("Ping {}", "Ping {}", r.target),
        ProbeKind::Trace => t!("Traceroute {}", "Traceroute {}", r.target),
    };
    match (&r.error, r.ip) {
        (Some(e), _) => (title, false, clean(e)),
        (None, Some(ip)) => {
            let text = match kind {
                ProbeKind::Ping => netalp::probe::ping_report(&r.target, ip, &r.replies),
                ProbeKind::Trace => netalp::probe::trace_report(&r.target, ip, &r.hops),
            };
            (title, true, text)
        }
        (None, None) => (title, false, String::new()),
    }
}

/// Screenshot mode: sample results instead of real packets.
/// Screenshots: plays the sample results in a couple of seconds.
fn demo_speed(cancel: &std::sync::atomic::AtomicBool, emit: &mut dyn FnMut(&netalp::speedtest::Results)) {
    use netalp::speedtest::{Phase, Results};
    let full = netalp::speedtest::demo();
    let mut r = Results { colo: full.colo.clone(), ..Default::default() };
    let steps = 24;
    for i in 0..steps {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let f = (i + 1) as f32 / steps as f32;
        r.progress = f;
        r.phase = Some(if f < 0.3 { Phase::Latency } else if f < 0.7 { Phase::Download } else { Phase::Upload });
        r.latency = full.latency[..((f * 3.0).min(1.0) * full.latency.len() as f32) as usize].to_vec();
        if f >= 0.3 {
            r.down = full.down[..(((f - 0.3) / 0.4).min(1.0) * full.down.len() as f32) as usize].to_vec();
        }
        if f >= 0.7 {
            r.up = full.up[..(((f - 0.7) / 0.3).min(1.0) * full.up.len() as f32) as usize].to_vec();
        }
        emit(&r);
        std::thread::sleep(Duration::from_millis(80));
    }
}

fn demo_probe(kind: ProbeKind, count: usize, cancel: &std::sync::atomic::AtomicBool, emit: &mut dyn FnMut(&ProbeRun)) {
    use netalp::probe::Hop;
    use std::net::IpAddr;
    let mut r = ProbeRun::default();
    match kind {
        ProbeKind::Ping => {
            let pattern = [12.4, 13.1, 11.8, 12.9, 38.2, 12.2, 12.6, -1.0, 13.4, 14.0, 12.1, 11.9, 12.5, 15.8, 12.8, 12.3, 12.6, 13.2, 12.0, 11.7];
            for i in 0..count {
                if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                let v = pattern[i % pattern.len()];
                r.replies.push((v > 0.0).then_some(v));
                emit(&r);
                std::thread::sleep(Duration::from_millis(30));
            }
        }
        ProbeKind::Trace => {
            let hops: [(Option<[u8; 4]>, f64); 9] = [
                (Some([192, 168, 1, 1]), 1.8),
                (Some([100, 70, 0, 1]), 8.9),
                (None, 0.0),
                (Some([195, 175, 84, 12]), 11.6),
                (Some([195, 175, 166, 41]), 12.4),
                (None, 0.0),
                (Some([72, 14, 215, 165]), 14.1),
                (Some([142, 251, 52, 89]), 14.6),
                (Some([1, 1, 1, 1]), 14.9),
            ];
            for (i, (a, ms)) in hops.iter().enumerate() {
                let addr = a.map(IpAddr::from);
                r.hops.push(Hop { ttl: i as u8 + 1, addr, ms: addr.map(|_| *ms), reached: i + 1 == hops.len() });
                emit(&r);
                std::thread::sleep(Duration::from_millis(30));
            }
        }
    }
}

/// The first line of an error, short enough for a toast.
fn reason(error: &str) -> Option<String> {
    let line = error.lines().next()?.trim().trim_end_matches(':');
    (!line.is_empty()).then(|| if line.chars().count() > 180 { line.chars().take(179).chain(['…']).collect() } else { line.to_string() })
}

fn sample_settings() -> NetworkBackup {
    use netalp::backup::{DnsBackup, ProxyBackup};
    let dns = |name: &str| DnsBackup {
        interface: name.into(),
        servers: Some(vec!["8.8.8.8".into(), "8.8.4.4".into()]),
        extra: Default::default(),
    };
    NetworkBackup {
        format: backup::FORMAT,
        created: "2026-12-08 21:36".into(),
        os: netalp::third_party::current_platform().into(),
        dns: vec![dns("Ethernet"), dns("Wi-Fi")],
        proxy: ProxyBackup::default(),
    }
}

fn sample_path() -> netalp::diagnose::Path {
    netalp::diagnose::Path { adapter: Some("Wi-Fi".into()), router: Some(1.8), provider: Some(8.9), internet: Some(14.2), online: true }
}

fn sample_checks() -> Vec<Check> {
    use netalp::diagnose::State;
    let c = |kind, state, detail: String, fix| Check::new(kind, state, detail).fix(fix);
    vec![
        c(Kind::Adapter, State::Ok, ts("Connected through Wi-Fi", "Wi-Fi üzerinden bağlı").into(), None),
        c(Kind::Router, State::Ok, ts("Answers in 1.8 ms", "1.8 ms içinde yanıt veriyor").into(), None),
        c(Kind::Internet, State::Ok, t!("Reachable · 14 ms to 1.1.1.1", "Erişilebilir · 14 ms (1.1.1.1)"), None),
        c(
            Kind::Lookup,
            State::Problem,
            t!("Took 1840 ms. Your DNS server is slow; Cloudflare DNS answers in 14 ms.", "1840 ms sürdü. DNS sunucunuz yavaş; Cloudflare DNS 14 ms'de yanıt veriyor."),
            Some(Action::SetDns(netalp::DnsProvider::Cloudflare)),
        ),
        c(Kind::Websites, State::Ok, t!("example.com answers in 22 ms", "example.com 22 ms'de yanıt veriyor"), None),
        c(Kind::Proxy, State::Ok, ts("Off", "Kapalı").into(), None),
        c(Kind::DnsSettings, State::Ok, "Google DNS".into(), None),
        c(Kind::Firewall, State::Ok, ts("Windows Firewall is on", "Windows Firewall açık").into(), None),
    ]
}

/// The repair in sample-data mode: nothing runs. `NETALP_DEV_BAD` shows one
/// that doesn't help.
fn sample_repair(before: &[Check]) -> netalp::repair::Report {
    use netalp::diagnose::State;
    let helps = !dev_flag("NETALP_DEV_BAD");
    let mut checks = before.to_vec();
    for c in checks.iter_mut().filter(|c| helps && c.state == State::Problem) {
        *c = Check::new(c.kind, State::Ok, t!("{} resolved in 14 ms", "{} 14 ms'de çözüldü", netalp::diagnose::LOOKUP_HOST));
    }
    let after = Snapshot { settings: Ok(sample_settings()), checks, path: sample_path() };
    let (solved, left) = netalp::repair::compare(before, &after, None);
    netalp::repair::Report { steps: Vec::new(), solved, left, after: Some(after) }
}

fn sample_report() -> String {
    let (iface, gw) = if i18n::is_tr() { ("Arayüz   ", "Ağ geçidi") } else { ("Interface", "Gateway  ") };
    let header = ts("=== Network configuration ===", "=== Ağ yapılandırması ===");
    let block = |name: &str, ip: &str| format!("{iface} : {name}\nIPv4      : {ip}\n{gw} : 192.168.1.1\nDNS       : 8.8.8.8, 8.8.4.4\n");
    format!("{header}\n{}\n{}", block("Ethernet", "192.168.1.20"), block("Wi-Fi", "192.168.1.34"))
}

// ------------------------------------------------------------------ root

pub fn root() -> Element {
    let ctl = use_context::<WindowCtl>();
    let ui = use_context_provider(|| {
        let theme = dev_var("NETALP_DEV_THEME").and_then(|v| ThemeChoice::from_code(&v)).unwrap_or_else(ThemeChoice::load);
        let page = dev_var("NETALP_DEV_PAGE").and_then(|k| Page::from_key(&k)).unwrap_or(Page::Overview);
        if screenshot_mode() {
            netalp::history::use_sample_data();
        } else {
            netalp::history::start_recording();
        }
        Ui {
            page: Signal::new(page),
            search: Signal::new(dev_flag("NETALP_DEV_SEARCH")),
            theme: Signal::new(theme),
            lang: Signal::new(i18n::lang()),
            dark: Signal::new(resolve_dark(theme, ctl.system_dark())),
            busy: Signal::new(None),
            log: Signal::new(Vec::new()),
            toast: Signal::new(None),
            current: Signal::new(None),
            backup: Signal::new(None),
            checks: Signal::new(None),
            path: Signal::new(None),
            checking: Signal::new(false),
            checked_at: Signal::new(None),
            report: Signal::new(None),
            report_at: Signal::new(None),
            wifi: Signal::new(WifiState::Idle),
            wifi_at: Signal::new(None),
            adapters: Signal::new(None),
            adapters_loading: Signal::new(false),
            adapters_at: Signal::new(None),
            devices: Signal::new(None),
            devices_loading: Signal::new(false),
            devices_at: Signal::new(None),
            ethernet: Signal::new(None),
            ethernet_loading: Signal::new(false),
            ethernet_at: Signal::new(None),
            ethernet_watch: Signal::new(None),
            ethernet_watching: Signal::new(false),
            history_rev: Signal::new(0),
            probe: Signal::new(ProbeState::default()),
            hosts_rev: Signal::new(0),
            bench: Signal::new(BenchState::default()),
            speed: Signal::new(SpeedState::default()),
            speed_cancel: Signal::new(None),
            bench_cancel: Signal::new(None),
            probe_cancel: Signal::new(None),
            toast_seq: Signal::new(0),
        }
    });
    use_hook(move || {
        ui.refresh_current();
        // Debug builds: NETALP_DEV_TOUR=1 (or a list of page keys) shows the
        // pages one after another, so one run is enough for all screenshots.
        if let Some(tour) = dev_var("NETALP_DEV_TOUR").filter(|_| screenshot_mode()) {
            const ALL: [&str; 23] = [
                "overview", "smart", "report", "speed", "ping", "bench", "privacy", "live", "apps", "usage", "history", "wifi", "ethernet",
                "devices", "adapters", "dns", "proxy", "hosts", "firewall", "profiles", "activity", "settings", "about",
            ];
            spawn(async move {
                let list: Vec<&str> = if tour == "1" { ALL.to_vec() } else { tour.split(',').collect() };
                for page in list.into_iter().filter_map(Page::from_key) {
                    ui.go(page);
                    worker::sleep(Duration::from_millis(2200)).await;
                }
                let mut search = ui.search;
                search.set(true);
            });
        }
        if dev_flag("NETALP_DEV_CHECK") {
            ui.run_checks();
        }
        let mut search = ui.search;
        spawn(async move {
            loop {
                crate::shell::search_key().await;
                let open = *search.peek();
                search.set(!open);
            }
        });
    });

    let dark = (ui.dark)();
    let _ = ui.lang.read();
    let page = (ui.page)();
    ctl.set_title(&format!("Netalp · {}", page.title()));

    rsx! {
        style { {CSS} }
        div { class: if dark { "app dark" } else { "app" },
            TitleBar {}
            div { class: "body",
                SectionTabs {}
                div { class: if matches!(page, Page::Overview | Page::About) { "main dash" } else { "main" },
                    {pages::page(page)}
                }
            }
            Scrollbar {}
            ToastView {}
            if (ui.search)() {
                Search {}
            }
        }
    }
}

/// The bar at the right edge of pages that don't fit (see scroll.rs, which
/// also handles the mouse).
#[component]
fn Scrollbar() -> Element {
    let mut bar = use_signal(|| None::<crate::scroll::Bar>);
    use_hook(move || {
        spawn(async move {
            loop {
                bar.set(crate::scroll::changed().await);
            }
        });
    });
    let Some(b) = bar() else { return rsx! {} };
    let width = if b.hot { 9.0 } else { 6.0 };
    let left = b.right - 8.0 - width / 2.0 - 1.0;
    rsx! {
        div { class: "scroll", style: "left:{left}px;top:{b.top}px;width:{width}px;height:{b.height}px",
            div { class: if b.hot { "thumb hot" } else { "thumb" }, style: "top:{b.thumb}px;height:{b.thumb_height}px" }
        }
    }
}

#[component]
fn TitleBar() -> Element {
    let ui = use_ui();
    let ctl = use_context::<WindowCtl>();
    let p = ui.pal();
    let page = (ui.page)();
    let tr = i18n::is_tr();
    let busy = ui.busy.read().clone();
    let status = match (busy, (ui.checking)()) {
        (Some(b), _) => Some(b),
        (None, true) => Some(ts("Checking…", "Kontrol ediliyor…").to_string()),
        _ if !netalp::elevate::is_elevated() && !screenshot_mode() => Some(ts("Preview", "Önizleme").to_string()),
        _ => None,
    };
    let tools = [
        (Page::Activity, "clock"),
        (Page::Settings, "gear"),
        (Page::About, "info"),
    ];
    let (c1, c2, c3) = (ctl.clone(), ctl.clone(), ctl.clone());
    let mut search = ui.search;
    rsx! {
        div { class: "titlebar",
            div { class: "logo", onmousedown: move |_| ctl.drag(),
                Wordmark { height: 16, ink: p.text.to_string() }
            }
            for g in GROUPS.iter() {
                button {
                    key: "{g.en}",
                    class: if g.pages.contains(&page) { "nav on" } else { "nav" },
                    onclick: move |_| ui.go(g.pages[0]),
                    if tr { "{g.tr}" } else { "{g.en}" }
                }
            }
            div { class: "drag", onmousedown: move |_| c2.drag(),
                if let Some(s) = status {
                    span { class: "dot busy" }
                    span { class: "ell", "{s}" }
                }
            }
            button { class: "find", aria_label: ts("Search pages", "Sayfalarda ara"), onclick: move |_| search.set(true),
                Icon { name: "search", color: p.faint.to_string(), size: 14, weight: 2.0 }
                span { style: "flex:1;text-align:left", {ts("Search", "Ara")} }
                span { class: "kbd", if cfg!(target_os = "macos") { "Cmd K" } else { "Ctrl K" } }
            }
            div { class: "tools",
                for (target, icon) in tools {
                    button {
                        key: "{icon}",
                        class: if page == target { "tool on" } else { "tool" },
                        aria_label: "{target.title()}",
                        onclick: move |_| ui.go(target),
                        Icon { name: icon, color: if page == target { p.text.to_string() } else { p.muted.to_string() }, size: 16 }
                    }
                }
            }
            button { class: "wbtn", aria_label: ts("Minimize", "Simge durumuna küçült"), onclick: move |_| c1.minimize(),
                Glyph { name: "min", color: p.muted.to_string() }
            }
            button { class: "wbtn x", aria_label: ts("Close", "Kapat"), onclick: move |_| c3.close(),
                Glyph { name: "close", color: p.muted.to_string() }
            }
        }
    }
}

/// The pages of the open section, as tabs. Nothing for single pages.
#[component]
fn SectionTabs() -> Element {
    let ui = use_ui();
    let page = (ui.page)();
    let Some(g) = GROUPS.iter().find(|g| g.pages.contains(&page) && g.pages.len() > 1) else {
        return rsx! {};
    };
    rsx! {
        div { class: "tabs", role: "tablist",
            for sub in g.pages.iter().copied() {
                button {
                    key: "{sub:?}",
                    role: "tab",
                    class: if sub == page { "tab on" } else { "tab" },
                    onclick: move |_| ui.go(sub),
                    span { "{sub.title()}" }
                    span { class: "bar" }
                }
            }
        }
    }
}

/// Lower case for searching; Turkish letters match their plain forms, so
/// "guvenlik" finds "Güvenlik duvarı".
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| *c != '\u{307}')
        .map(|c| match c {
            'ı' => 'i',
            'ğ' => 'g',
            'ü' => 'u',
            'ş' => 's',
            'ö' => 'o',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Section label (empty for Activity, Settings, About) and page.
fn search_pages(query: &str) -> Vec<(&'static str, Page)> {
    let q = fold(query.trim());
    let tr = i18n::is_tr();
    GROUPS
        .iter()
        .flat_map(|g| g.pages.iter().map(move |p| (if g.pages.len() == 1 { "" } else if tr { g.tr } else { g.en }, *p)))
        .chain([Page::Activity, Page::Settings, Page::About].map(|p| ("", p)))
        .filter(|(g, p)| fold(&format!("{g} {}", p.title())).contains(&q))
        .collect()
}

#[component]
fn Search() -> Element {
    let ui = use_ui();
    let p = ui.pal();
    let mut search = ui.search;
    let mut query = use_signal(String::new);
    let mut sel = use_signal(|| 0usize);
    use_hook(crate::shell::focus_search);
    let hits: Vec<_> = search_pages(&query.read()).into_iter().take(9).collect();
    let n = hits.len();
    let on = sel().min(n.saturating_sub(1));
    let picked = hits.get(on).map(|h| h.1);
    rsx! {
        div { class: "veil", onclick: move |_| search.set(false),
            div { class: "palette", onclick: move |e| e.stop_propagation(),
                div { class: "search big",
                    Icon { name: "search", color: p.faint.to_string(), size: 17, weight: 2.0 }
                    input {
                        id: crate::shell::SEARCH_ID,
                        r#type: "text",
                        placeholder: ts("Go to a page", "Bir sayfaya git"),
                        value: "{query}",
                        oninput: move |e| {
                            query.set(e.value());
                            sel.set(0);
                        },
                        onkeydown: move |e| match e.key() {
                            dioxus_html::Key::Escape => search.set(false),
                            dioxus_html::Key::ArrowDown => {
                                e.prevent_default();
                                sel.set((on + 1).min(n.saturating_sub(1)));
                            }
                            dioxus_html::Key::ArrowUp => {
                                e.prevent_default();
                                sel.set(on.saturating_sub(1));
                            }
                            dioxus_html::Key::Enter => {
                                if let Some(t) = picked {
                                    search.set(false);
                                    ui.go(t);
                                }
                            }
                            _ => {}
                        },
                    }
                }
                for (i, (group, target)) in hits.into_iter().enumerate() {
                    button {
                        key: "{target:?}",
                        class: if i == on { "hit on" } else { "hit" },
                        onclick: move |_| {
                            search.set(false);
                            ui.go(target);
                        },
                        span { style: "flex:1;text-align:left", "{target.title()}" }
                        span { class: "note", "{group}" }
                    }
                }
                if n == 0 {
                    div { class: "hit", {ts("No page matches.", "Eşleşen sayfa yok.")} }
                }
            }
        }
    }
}

#[component]
fn ToastView() -> Element {
    let ui = use_ui();
    let p = ui.pal();
    let toast = ui.toast.read().clone();
    let Some(t) = toast else {
        return rsx! {};
    };
    rsx! {
        div { class: "toast",
            span { class: "i",
                if t.ok {
                    Icon { name: "check", color: p.text.to_string(), size: 14, weight: 2.5 }
                } else {
                    "!"
                }
            }
            span { "{t.text}" }
            a { onclick: move |_| ui.go(Page::Activity), {ts("Details", "Ayrıntılar")} }
        }
    }
}

// ------------------------------------------------------------------ locked screen

/// Why elevation failed (shown on the locked screen).
pub static LOCK_REASON: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Shown when Netalp runs without administrator rights and couldn't elevate.
pub fn locked_root() -> Element {
    let ctl = use_context::<WindowCtl>();
    let dark = ThemeChoice::load() == ThemeChoice::Dark || (ThemeChoice::load() == ThemeChoice::System && ctl.system_dark());
    let p = if dark { DARK } else { LIGHT };
    let mut reason = use_signal(|| LOCK_REASON.get().cloned().unwrap_or_default());
    let (c1, c2) = (ctl.clone(), ctl.clone());
    let what = if cfg!(windows) {
        ts(
            "Netalp changes network settings, which needs administrator rights. Restart it and choose Yes in the prompt.",
            "Netalp ağ ayarlarını değiştirir; bunun için yönetici yetkisi gerekir. Yeniden başlatıp istemde Evet'i seçin.",
        )
    } else {
        ts(
            "Netalp changes network settings, which needs root rights. Restart it and enter your password in the prompt.",
            "Netalp ağ ayarlarını değiştirir; bunun için root yetkisi gerekir. Yeniden başlatıp istemde parolanızı girin.",
        )
    };
    rsx! {
        style { {CSS} }
        div { class: if dark { "app dark" } else { "app" },
            div { class: "titlebar",
                div { class: "drag", onmousedown: move |_| c1.drag(),
                    Wordmark { height: 14, ink: p.text.to_string() }
                }
                button { class: "wbtn x", aria_label: ts("Close", "Kapat"), onclick: move |_| c2.close(),
                    Glyph { name: "close", color: p.muted.to_string() }
                }
            }
            div { class: "locked",
                div { class: "card",
                    Emblem { size: 56, ink: p.text.to_string() }
                    div { class: "t", {ts("Administrator rights needed", "Yönetici yetkisi gerekiyor")} }
                    div { class: "d", "{what}" }
                    if !reason().is_empty() {
                        div { class: "r", "{reason}" }
                    }
                    div { class: "actions", style: "margin-top:8px",
                        button { class: "btn pri",
                            onclick: move |_| match netalp::elevate::relaunch_elevated() {
                                Ok(()) => std::process::exit(0),
                                Err(e) => reason.set(format!("{e:#}")),
                            },
                            {ts("Restart as administrator", "Yönetici olarak yeniden başlat")}
                        }
                        button { class: "btn ghost", onclick: move |_| ctl.close(), {ts("Exit", "Çıkış")} }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_ignores_case_and_turkish_letters() {
        assert_eq!(fold("Güvenlik DUVARI İzleme Işık"), "guvenlik duvari izleme isik");
        assert!(search_pages("dns").iter().any(|h| h.1 == Page::Dns));
        assert!(search_pages("zzz").is_empty());
        assert_eq!(search_pages("").len(), 23);
    }
}
