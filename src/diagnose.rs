//! Smart repair: quick connection checks and the fixes they suggest.
//!
//! [`run`] contacts public resolvers (1.1.1.1, 8.8.8.8) and looks up
//! `example.com`. [`run_full`] adds the adapter, router and firewall and
//! measures the way to the internet with a few pings to the router and 1.1.1.1.

use crate::backup::NetworkBackup;
use crate::{Action, DnsProvider};
use crate::probe;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Host used for the name-lookup check (reserved for documentation, RFC 2606).
pub const LOOKUP_HOST: &str = "example.com";
/// Addresses used for the "internet by address" check.
pub const PROBE_ADDRS: [&str; 2] = ["1.1.1.1:443", "8.8.8.8:443"];
const TIMEOUT: Duration = Duration::from_secs(3);
/// A lookup slower than this counts as a problem.
const SLOW_LOOKUP: Duration = Duration::from_millis(1500);
/// A DNS server that typically answers within this time isn't the cause.
const SLOW_SERVER_MS: f64 = 300.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ok,
    Problem,
    Skipped,
}

/// What a check looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Adapter,
    Router,
    Internet,
    Lookup,
    Websites,
    Proxy,
    DnsSettings,
    Firewall,
}

impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Kind::Adapter => crate::ts("Adapter", "Bağdaştırıcı"),
            Kind::Router => crate::ts("Router", "Modem"),
            Kind::Internet => crate::ts("Internet", "İnternet"),
            Kind::Lookup => crate::ts("DNS lookups", "DNS sorguları"),
            Kind::Websites => crate::ts("Websites", "Web siteleri"),
            Kind::Proxy => "Proxy",
            Kind::DnsSettings => crate::ts("DNS settings", "DNS ayarları"),
            Kind::Firewall => crate::ts("Firewall", "Güvenlik duvarı"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub kind: Kind,
    pub title: String,
    pub detail: String,
    pub state: State,
    /// Fix offered for a problem.
    pub fix: Option<Action>,
    /// What [`crate::repair`] tries when `fix` didn't help.
    pub then: Option<Action>,
}

impl Check {
    pub fn new(kind: Kind, state: State, detail: impl Into<String>) -> Check {
        Check { kind, title: kind.title().into(), detail: detail.into(), state, fix: None, then: None }
    }

    pub fn fix(mut self, fix: Option<Action>) -> Check {
        self.fix = fix;
        self
    }

    fn then(mut self, then: Option<Action>) -> Check {
        self.then = then;
        self
    }
}

fn ms(d: Duration) -> u128 {
    d.as_millis()
}

/// Connects to the first reachable address; returns it and the time taken.
fn reach(addrs: &[SocketAddr]) -> Option<(SocketAddr, Duration)> {
    addrs.iter().find_map(|a| {
        let start = Instant::now();
        TcpStream::connect_timeout(a, TIMEOUT).ok().map(|_| (*a, start.elapsed()))
    })
}

fn reach_by_address() -> Option<(SocketAddr, Duration)> {
    let probes: Vec<SocketAddr> = PROBE_ADDRS.iter().filter_map(|a| a.parse().ok()).collect();
    reach(&probes)
}

/// Looks up [`LOOKUP_HOST`] the way every program does.
fn look_up() -> Vec<SocketAddr> {
    (LOOKUP_HOST, 443).to_socket_addrs().map(|i| i.collect()).unwrap_or_default()
}

/// Whether the internet answers, by address or through a website.
pub fn online() -> bool {
    reach_by_address().is_some() || reach(&look_up()).is_some()
}

/// Whether names resolve; `None` without a connection, when nobody can tell.
pub fn names_resolve() -> Option<bool> {
    if !look_up().is_empty() {
        Some(true)
    } else {
        reach_by_address().map(|_| false)
    }
}

/// How DNS servers answer when asked directly, without the system's cache.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct DnsTimes {
    /// Typical time in ms of the server in use; `None` = no answer.
    current: Option<f64>,
    /// The fastest provider Netalp can switch to that isn't in use now.
    best: Option<(DnsProvider, f64)>,
}

impl DnsTimes {
    /// Asks the server in use and the three providers at the same time.
    fn measure() -> DnsTimes {
        let servers = crate::dnsbench::servers(&crate::dnsbench::current_dns());
        let times: Vec<Option<f64>> = std::thread::scope(|s| {
            let jobs: Vec<_> = servers.iter().map(|v| s.spawn(|| crate::dnsbench::quick(v.addr, LOOKUP_HOST))).collect();
            jobs.into_iter().map(|j| j.join().unwrap_or(None)).collect()
        });
        let mut out = DnsTimes::default();
        for (v, t) in servers.iter().zip(times) {
            match (v.current, v.provider, t) {
                (true, _, t) => out.current = t,
                (false, Some(p), Some(t)) if out.best.is_none_or(|(_, b)| t < b) => out.best = Some((p, t)),
                _ => {}
            }
        }
        out
    }
}

/// Host and port of a proxy setting: "host:port", "http://host:port" or the
/// per-protocol form "http=host:port;https=host:port".
fn proxy_address(server: &str) -> Option<(String, u16)> {
    let parts: Vec<&str> = server.split([';', ' ']).map(str::trim).filter(|p| !p.is_empty()).collect();
    let pick = |key: &str| parts.iter().find_map(|p| p.strip_prefix(key));
    let one = pick("https=").or_else(|| pick("http=")).or_else(|| pick("socks=")).or_else(|| parts.first().copied())?;
    let one = one.rsplit("://").next()?.trim_end_matches('/');
    let (host, port) = match one.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(':') => (h, p.parse().ok()?),
        _ => (one, 80),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    (!host.is_empty()).then(|| (host.to_string(), port))
}

/// Whether the proxy accepts connections; `None` if that can't be told.
fn proxy_answers(server: &str, names_work: bool) -> Option<bool> {
    let (host, port) = proxy_address(server)?;
    match (host.as_str(), port).to_socket_addrs().map(|i| i.collect::<Vec<_>>()) {
        Ok(a) if !a.is_empty() => Some(reach(&a).is_some()),
        _ => names_work.then_some(false),
    }
}

/// What was measured; [`judge`] turns it into checks.
#[derive(Debug, Clone, Default)]
struct Facts {
    by_address: Option<(IpAddr, Duration)>,
    /// The name resolved, and how long that took.
    found: bool,
    took: Duration,
    /// Time to connect to the website.
    site: Option<Duration>,
    /// Measured only when lookups fail or are slow.
    dns: Option<DnsTimes>,
    proxy_answers: Option<bool>,
}

/// Runs the checks that need no administrator tools. `settings` is the current
/// DNS/proxy configuration (`backup::capture()`), if it could be read.
pub fn run(settings: Option<&NetworkBackup>) -> Vec<Check> {
    let by_address = reach_by_address().map(|(a, t)| (a.ip(), t));
    let start = Instant::now();
    let addrs = look_up();
    let took = start.elapsed();
    let found = !addrs.is_empty();
    let site = reach(&addrs).map(|(_, t)| t);
    let online = by_address.is_some() || site.is_some();
    let proxy = settings.map(|s| &s.proxy).filter(|p| p.enabled).and_then(|p| p.server.as_deref());
    judge(
        &Facts {
            by_address,
            found,
            took,
            site,
            dns: (online && (!found || took > SLOW_LOOKUP)).then(DnsTimes::measure),
            proxy_answers: proxy.and_then(|s| proxy_answers(s, found)),
        },
        settings,
    )
}

fn judge(f: &Facts, settings: Option<&NetworkBackup>) -> Vec<Check> {
    let online = f.by_address.is_some() || f.site.is_some();
    let internet = match (f.by_address, f.site) {
        (Some((ip, t)), _) => Check::new(Kind::Internet, State::Ok, t!("Reachable · {} ms to {}", "Erişilebilir · {} ms ({})", ms(t), ip)),
        // Some networks block the two addresses but not the web.
        (None, Some(t)) => Check::new(Kind::Internet, State::Ok, t!("Reachable · {} ms to {}", "Erişilebilir · {} ms ({})", ms(t), LOOKUP_HOST)),
        (None, None) => Check::new(Kind::Internet, State::Problem, crate::ts("Can't reach the internet by address. The connection or router may be down.", "İnternete adresle ulaşılamıyor. Bağlantı ya da modem kapalı olabilir."))
            .fix(Some(Action::RenewIp))
            .then(cfg!(windows).then_some(Action::RestartAdapter)),
    };

    let websites = match (f.found, f.site) {
        (false, _) => Check::new(Kind::Websites, State::Skipped, crate::ts("Skipped: no address to try.", "Atlandı: denenecek adres yok.")),
        (true, Some(t)) => Check::new(Kind::Websites, State::Ok, t!("{} answers in {} ms", "{} {} ms'de yanıt veriyor", LOOKUP_HOST, ms(t))),
        (true, None) if !online => Check::new(Kind::Websites, State::Skipped, crate::ts("Skipped: no internet connection.", "Atlandı: internet bağlantısı yok.")),
        (true, None) => Check::new(Kind::Websites, State::Problem, crate::ts("The name resolves but the site can't be reached.", "Ad çözülüyor ama siteye ulaşılamıyor.")).fix(Some(Action::FlushDns)),
    };

    let proxy = match settings.map(|s| &s.proxy) {
        None => Check::new(Kind::Proxy, State::Skipped, crate::ts("Couldn't read the proxy settings.", "Proxy ayarları okunamadı.")),
        Some(p) if !p.enabled => Check::new(Kind::Proxy, State::Ok, crate::ts("Off", "Kapalı")),
        Some(p) => {
            let server = p.server.clone().unwrap_or_default();
            // The other checks connect directly, so only this one notices a
            // proxy that keeps browsers offline.
            if f.proxy_answers == Some(false) {
                Check::new(Kind::Proxy, State::Problem, t!("On · {server} doesn't answer. Apps that use it can't get online.", "Açık · {server} yanıt vermiyor. Onu kullanan uygulamalar internete çıkamaz.")).fix(Some(Action::ClearProxy))
            } else {
                Check::new(Kind::Proxy, State::Ok, t!("On · {server}", "Açık · {server}"))
            }
        }
    };

    let dns_settings = match settings {
        None => Check::new(Kind::DnsSettings, State::Skipped, crate::ts("Couldn't read the DNS settings.", "DNS ayarları okunamadı.")),
        Some(s) => Check::new(Kind::DnsSettings, State::Ok, describe_dns(s)),
    };
    vec![internet, lookup_check(f, online, settings), websites, proxy, dns_settings]
}

fn lookup_check(f: &Facts, online: bool, settings: Option<&NetworkBackup>) -> Check {
    let title = Kind::Lookup;
    let took = ms(f.took);
    let dns = f.dns.unwrap_or_default();
    let best = dns.best.map(|(p, _)| Action::SetDns(p));
    if !f.found {
        if !online {
            return Check::new(title, State::Skipped, crate::ts("Skipped: no internet connection.", "Atlandı: internet bağlantısı yok."));
        }
        // Asked directly, the server answers: this computer's cache is at fault.
        if dns.current.is_some() {
            return Check::new(title, State::Problem, crate::ts("Names don't resolve, though the DNS server answers.", "DNS sunucusu yanıt veriyor ama adlar çözülmüyor.")).fix(Some(Action::FlushDns)).then(best);
        }
        if best.is_some() {
            return Check::new(title, State::Problem, crate::ts("Names don't resolve. Your DNS server doesn't answer.", "Adlar çözülmüyor. DNS sunucunuz yanıt vermiyor.")).fix(best);
        }
        let own = settings.is_some_and(|s| s.dns.iter().any(|d| d.servers.as_ref().is_some_and(|v| !v.is_empty())));
        return Check::new(title, State::Problem, crate::ts("Names don't resolve and no DNS server answers. This network may block them; restart the router.", "Adlar çözülmüyor, hiçbir DNS sunucusu yanıt vermiyor. Bu ağ engelliyor olabilir; modemi yeniden başlatın."))
            .fix(own.then_some(Action::ResetDns));
    }
    let fine = |detail| Check::new(title, State::Ok, detail);
    if f.took <= SLOW_LOOKUP || f.dns.is_none() {
        return fine(t!("{} resolved in {} ms", "{} {} ms'de çözüldü", LOOKUP_HOST, took));
    }
    match (dns.current, dns.best) {
        // One slow lookup isn't a slow server.
        (Some(c), _) if c <= SLOW_SERVER_MS => fine(t!("The first lookup took {took} ms; now the server answers in {c:.0} ms", "İlk sorgu {took} ms sürdü; sunucu şimdi {c:.0} ms'de yanıt veriyor")),
        (c, Some((p, b))) if c.is_none_or(|c| b < c * 0.7) => {
            Check::new(title, State::Problem, t!("Took {took} ms. Your DNS server is slow; {} answers in {b:.0} ms.", "{took} ms sürdü. DNS sunucunuz yavaş; {} {b:.0} ms'de yanıt veriyor.", p.name())).fix(best)
        }
        _ => Check::new(title, State::Problem, t!("Took {took} ms, and other DNS servers aren't faster. The connection itself is slow.", "{took} ms sürdü, başka DNS sunucuları da daha hızlı değil. Bağlantının kendisi yavaş.")),
    }
}

/// The way from this computer to the internet, as far as it answered.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Path {
    /// Name of the adapter in use (or connected, but without an address);
    /// `None` when nothing is connected.
    pub adapter: Option<String>,
    /// Round-trip times in ms; `None` when there was no reply, which is often
    /// normal for the router and the provider.
    pub router: Option<f64>,
    pub provider: Option<f64>,
    pub internet: Option<f64>,
    /// The internet answered (by ping or by connecting).
    pub online: bool,
}

/// Where the connection stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Break {
    /// No connected adapter.
    Adapter,
    /// The router doesn't answer and there is no internet.
    Router,
    /// The router answers, the internet doesn't.
    Beyond,
}

impl Path {
    pub fn broken_at(&self) -> Option<Break> {
        if self.online {
            None
        } else if self.adapter.is_none() {
            Some(Break::Adapter)
        } else if self.router.is_none() {
            Some(Break::Router)
        } else {
            Some(Break::Beyond)
        }
    }
}

/// Address the way to the internet is measured to.
const PATH_TARGET: IpAddr = IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1));
/// The provider answers within the first hops or not at all.
const PATH_HOPS: u8 = 6;

/// Fastest of `count` pings.
fn best_ping(ip: IpAddr, count: usize) -> Option<f64> {
    let mut best: Option<f64> = None;
    let _ = probe::ping(ip, count, &AtomicBool::new(false), &mut |_, r| {
        if let Some(ms) = r {
            best = Some(best.map_or(ms, |b| b.min(ms)));
        }
    });
    best
}

/// Round trip to the first router past the home network.
fn provider_ping() -> Option<f64> {
    let stop = AtomicBool::new(false);
    let mut found = None;
    let _ = probe::trace(PATH_TARGET, &stop, &mut |h| {
        if found.is_none() && !h.reached && h.ttl > 1 && h.addr.is_some_and(probe::beyond_home) {
            found = h.ms;
        }
        if found.is_some() || h.reached || h.ttl >= PATH_HOPS {
            stop.store(true, Ordering::Relaxed);
        }
    });
    found
}

/// All eight checks, in the order the connection runs, and the measured path.
pub fn run_full(settings: Option<&NetworkBackup>) -> (Vec<Check>, Path) {
    std::thread::scope(|s| {
        let firewall = s.spawn(|| crate::firewall::read().ok());
        let internet = s.spawn(|| best_ping(PATH_TARGET, 2));
        let provider = s.spawn(provider_ping);
        let local = s.spawn(|| {
            let adapters = crate::adapters::read().ok();
            let used = adapters.as_ref().and_then(|l| l.iter().find(|a| a.in_use() && !a.is_virtual).or_else(|| l.iter().find(|a| a.in_use()))).cloned();
            let gateway = used.as_ref().and_then(|a| a.gateways.iter().find_map(|g| g.parse::<IpAddr>().ok()));
            // Connected to something that gave it no address.
            let stuck = if used.is_some() { None } else { adapters.as_ref().and_then(|l| l.iter().find(|a| a.up && !a.is_virtual)).map(|a| a.name.clone()) };
            (adapters.is_some(), used, stuck, gateway.and_then(|g| best_ping(g, 2)))
        });
        let base = run(settings);
        let (read_ok, used, stuck, router) = local.join().unwrap_or((false, None, None, None));
        let internet = internet.join().unwrap_or(None);
        let no_address = stuck.is_some();
        let path = Path {
            adapter: used.as_ref().map(|a| a.name.clone()).or(stuck),
            router,
            provider: provider.join().unwrap_or(None),
            internet,
            online: internet.is_some() || base.iter().any(|c| c.kind == Kind::Internet && c.state == State::Ok),
        };
        let firewall = firewall_check(firewall.join().unwrap_or(None).as_ref());
        (assemble(read_ok, no_address, &path, base, firewall), path)
    })
}

/// Puts the checks in the order the connection runs.
fn assemble(read_ok: bool, no_address: bool, path: &Path, mut base: Vec<Check>, firewall: Check) -> Vec<Check> {
    if let Some(c) = base.iter_mut().find(|c| c.kind == Kind::Internet && c.state == State::Problem) {
        if path.online {
            // The two addresses are blocked, but ping gets through.
            *c = Check::new(Kind::Internet, State::Ok, t!("Reachable · {} to {PATH_TARGET}", "Erişilebilir · {} ({PATH_TARGET})", path.internet.map(probe::fmt_ms).unwrap_or_default()));
        } else if read_ok && path.adapter.is_none() {
            // Nothing to renew until something is connected.
            (c.fix, c.then) = (None, None);
        } else if path.router.is_some() {
            c.detail = crate::ts("The router answers but has no internet. If the fix doesn't help, restart the router or call your provider.", "Modem yanıt veriyor ama internete çıkamıyor. Onarım işe yaramazsa modemi yeniden başlatın veya sağlayıcınızı arayın.").into();
        }
    }
    let mut out = vec![adapter_check(read_ok, no_address, path), router_check(no_address, path)];
    out.extend(base);
    out.push(firewall);
    out
}

fn adapter_check(read_ok: bool, no_address: bool, p: &Path) -> Check {
    match &p.adapter {
        Some(name) if no_address && !p.online => Check::new(Kind::Adapter, State::Problem, t!("{name} is connected but got no IP address from the router.", "{name} bağlı ama modemden IP adresi alamadı."))
            .fix(Some(Action::RenewIp))
            .then(cfg!(windows).then_some(Action::RestartAdapter)),
        Some(name) => Check::new(Kind::Adapter, State::Ok, t!("Connected through {name}", "{name} üzerinden bağlı")),
        None if !read_ok || p.online => Check::new(Kind::Adapter, State::Skipped, crate::ts("Couldn't tell which adapter is in use.", "Hangi bağdaştırıcının kullanıldığı anlaşılamadı.")),
        None => Check::new(Kind::Adapter, State::Problem, crate::ts("Nothing is connected. Plug in the cable or join a Wi-Fi network, then check again.", "Hiçbir şey bağlı değil. Kabloyu takın ya da bir Wi-Fi ağına bağlanın, sonra yeniden kontrol edin.")),
    }
}

fn router_check(no_address: bool, p: &Path) -> Check {
    match p.router {
        Some(ms) => Check::new(Kind::Router, State::Ok, t!("Answers in {}", "{} içinde yanıt veriyor", probe::fmt_ms(ms))),
        None if p.online => Check::new(Kind::Router, State::Skipped, crate::ts("Doesn't answer ping. That's normal for some routers.", "Ping'e yanıt vermiyor. Bazı modemlerde bu normaldir.")),
        None if p.adapter.is_none() => Check::new(Kind::Router, State::Skipped, crate::ts("Skipped: no connected adapter.", "Atlandı: bağlı bağdaştırıcı yok.")),
        None if no_address => Check::new(Kind::Router, State::Skipped, crate::ts("Skipped: no IP address.", "Atlandı: IP adresi yok.")),
        None => Check::new(Kind::Router, State::Problem, crate::ts("The router doesn't answer. Check that it's on.", "Modem yanıt vermiyor. Açık olduğunu kontrol edin."))
            .fix(Some(Action::RenewIp))
            .then(cfg!(windows).then_some(Action::RestartAdapter)),
    }
}

fn firewall_check(s: Option<&crate::firewall::Status>) -> Check {
    match s {
        Some(s) if !s.backend.is_empty() && s.profiles.iter().any(|p| p.active) => {
            let name = &s.backend;
            if s.on() {
                Check::new(Kind::Firewall, State::Ok, t!("{name} is on", "{name} açık"))
            } else if cfg!(windows) {
                Check::new(Kind::Firewall, State::Problem, t!("{name} is off on this network. Turn it on in Windows Security.", "{name} bu ağda kapalı. Windows Güvenliği'nden açın."))
            } else {
                Check::new(Kind::Firewall, State::Problem, t!("{name} is off on this network. Turn it on in your system's settings.", "{name} bu ağda kapalı. Sistem ayarlarınızdan açın."))
            }
        }
        _ => Check::new(Kind::Firewall, State::Skipped, crate::ts("Couldn't read the firewall.", "Güvenlik duvarı okunamadı.")),
    }
}

/// "Google DNS", "Automatic (from your router)", or the server list.
pub fn describe_dns(s: &NetworkBackup) -> String {
    match in_use(s) {
        Some(Some(p)) => p.name().to_string(),
        Some(None) => crate::ts("Automatic (from your router)", "Otomatik (modemden)").to_string(),
        None => {
            let mut all: Vec<String> = s.dns.iter().filter_map(|d| d.servers.clone()).flatten().collect();
            all.dedup();
            if all.is_empty() {
                "-".into()
            } else {
                all.join(", ")
            }
        }
    }
}

/// DNS used by every interface: `Some(None)` = automatic, `Some(Some(p))` =
/// a known provider, `None` = mixed or custom servers.
pub fn in_use(s: &NetworkBackup) -> Option<Option<DnsProvider>> {
    if s.dns.is_empty() {
        return None;
    }
    let auto = |d: &crate::backup::DnsBackup| d.servers.as_ref().is_none_or(|v| v.is_empty());
    if s.dns.iter().all(auto) {
        return Some(None);
    }
    [DnsProvider::Google, DnsProvider::Cloudflare, DnsProvider::Opendns].into_iter().find_map(|p| {
        let want: Vec<String> = p.servers().iter().map(|x| x.to_string()).collect();
        s.dns
            .iter()
            .all(|d| d.servers.as_ref().is_some_and(|v| v.iter().all(|x| want.contains(x)) && !v.is_empty()))
            .then_some(Some(p))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::{DnsBackup, ProxyBackup};

    fn settings(servers: Vec<Option<Vec<&str>>>) -> NetworkBackup {
        NetworkBackup {
            format: 1,
            created: String::new(),
            os: String::new(),
            dns: servers
                .into_iter()
                .enumerate()
                .map(|(i, s)| DnsBackup {
                    interface: format!("if{i}"),
                    servers: s.map(|v| v.into_iter().map(String::from).collect()),
                    extra: Default::default(),
                })
                .collect(),
            proxy: ProxyBackup::default(),
        }
    }

    #[test]
    fn path_shows_where_it_breaks() {
        let mut p = Path::default();
        assert_eq!(p.broken_at(), Some(Break::Adapter));
        p.adapter = Some("Ethernet".into());
        assert_eq!(p.broken_at(), Some(Break::Router));
        assert_eq!(router_check(false, &p).state, State::Problem);
        p.router = Some(1.0);
        assert_eq!(p.broken_at(), Some(Break::Beyond));
        p.online = true;
        assert_eq!(p.broken_at(), None);
        // A router that ignores ping isn't a problem while the internet works.
        p.router = None;
        assert_eq!(p.broken_at(), None);
        assert_eq!(router_check(false, &p).state, State::Skipped);
        assert_eq!(firewall_check(None).state, State::Skipped);
    }

    fn find(list: &[Check], kind: Kind) -> &Check {
        list.iter().find(|c| c.kind == kind).unwrap()
    }

    fn good() -> Facts {
        let t = Duration::from_millis(20);
        Facts { by_address: Some((PATH_TARGET, t)), found: true, took: t, site: Some(t), ..Default::default() }
    }

    #[test]
    fn no_problems_on_a_working_connection() {
        let s = settings(vec![None]);
        assert!(judge(&good(), Some(&s)).iter().all(|c| c.state == State::Ok && c.fix.is_none()));
        // 1.1.1.1 and 8.8.8.8 blocked, the web works: not a problem.
        let f = Facts { by_address: None, ..good() };
        assert_eq!(find(&judge(&f, Some(&s)), Kind::Internet).state, State::Ok);
    }

    #[test]
    fn failed_lookups_get_the_fix_that_fits() {
        let s = settings(vec![None]);
        let own = settings(vec![Some(vec!["9.9.9.9"])]);
        let google = Some((DnsProvider::Google, 15.0));
        let fail = |current, best, s: &NetworkBackup| {
            let f = Facts { found: false, site: None, dns: Some(DnsTimes { current, best }), ..good() };
            let list = judge(&f, Some(s));
            assert_eq!(find(&list, Kind::Websites).state, State::Skipped);
            let c = find(&list, Kind::Lookup).clone();
            assert_eq!(c.state, State::Problem);
            (c.fix, c.then)
        };
        let to_google = Some(Action::SetDns(DnsProvider::Google));
        // The server answers directly: the local cache first, then another server.
        assert_eq!(fail(Some(10.0), google, &s), (Some(Action::FlushDns), to_google.clone()));
        // It doesn't answer: a provider that does.
        assert_eq!(fail(None, google, &s), (to_google, None));
        // None answers: back to the router's server, if it isn't in use already.
        assert_eq!(fail(None, None, &own), (Some(Action::ResetDns), None));
        assert_eq!(fail(None, None, &s), (None, None));
    }

    #[test]
    fn slow_lookups_suggest_only_a_faster_server() {
        let slow = |current, best| {
            let f = Facts { took: Duration::from_millis(1840), dns: Some(DnsTimes { current, best }), ..good() };
            let c = find(&judge(&f, None), Kind::Lookup).clone();
            (c.state, c.fix)
        };
        let opendns = Some((DnsProvider::Opendns, 30.0));
        assert_eq!(slow(Some(900.0), opendns), (State::Problem, Some(Action::SetDns(DnsProvider::Opendns))));
        assert_eq!(slow(None, opendns), (State::Problem, Some(Action::SetDns(DnsProvider::Opendns))));
        // One slow lookup, a fast server: nothing to fix.
        assert_eq!(slow(Some(12.0), opendns), (State::Ok, None));
        // Everything is slow: switching wouldn't help.
        assert_eq!(slow(Some(900.0), Some((DnsProvider::Opendns, 850.0))), (State::Problem, None));
    }

    #[test]
    fn no_connection_is_one_problem_not_four() {
        let f = Facts { by_address: None, found: false, site: None, ..good() };
        let base = judge(&f, Some(&settings(vec![None])));
        let off = Check::new(Kind::Firewall, State::Ok, "");
        let problems = |l: &[Check]| l.iter().filter(|c| c.state == State::Problem).map(|c| (c.kind, c.fix.clone())).collect::<Vec<_>>();
        // Nothing plugged in: nothing Netalp could renew.
        assert_eq!(problems(&assemble(true, false, &Path::default(), base.clone(), off.clone())), [(Kind::Adapter, None), (Kind::Internet, None)]);
        // Connected, but the router gave no address.
        let p = Path { adapter: Some("Ethernet".into()), ..Default::default() };
        let renew = || Some(Action::RenewIp);
        assert_eq!(problems(&assemble(true, true, &p, base.clone(), off.clone())), [(Kind::Adapter, renew()), (Kind::Internet, renew())]);
        // The router answers, the internet doesn't.
        let p = Path { router: Some(1.0), ..p };
        let list = assemble(true, false, &p, base.clone(), off);
        assert_eq!(problems(&list), [(Kind::Internet, renew())]);
        assert_ne!(find(&list, Kind::Internet).detail, find(&base, Kind::Internet).detail, "says what to do next");
    }

    #[test]
    fn a_dead_proxy_is_a_problem() {
        let mut s = settings(vec![None]);
        s.proxy = ProxyBackup { enabled: true, server: Some("127.0.0.1:8080".into()), ..Default::default() };
        let with = |answers| find(&judge(&Facts { proxy_answers: answers, ..good() }, Some(&s)), Kind::Proxy).clone();
        assert_eq!(with(Some(false)).fix, Some(Action::ClearProxy));
        assert_eq!(with(Some(true)).state, State::Ok);
        assert_eq!(with(None).state, State::Ok);
    }

    /// Asks the real DNS servers: cargo test --lib live_dns_times -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_dns_times() {
        let t = DnsTimes::measure();
        println!("current: {:?} ms, best: {:?}", t.current, t.best);
        assert!(t.current.is_some() || t.best.is_some());
    }

    #[test]
    fn reads_proxy_addresses() {
        let p = |s: &str| proxy_address(s).map(|(h, p)| format!("{h}|{p}"));
        assert_eq!(p("10.0.0.5:3128").as_deref(), Some("10.0.0.5|3128"));
        assert_eq!(p("http://proxy.local:8080/").as_deref(), Some("proxy.local|8080"));
        assert_eq!(p("http=a:1;https=b:2;ftp=c:3").as_deref(), Some("b|2"));
        assert_eq!(p("[::1]:8888").as_deref(), Some("::1|8888"));
        assert_eq!(p("proxy").as_deref(), Some("proxy|80"));
        assert_eq!(p(""), None);
    }

    #[test]
    fn detects_provider_in_use() {
        assert_eq!(in_use(&settings(vec![Some(vec!["8.8.8.8", "8.8.4.4"]), Some(vec!["8.8.8.8"])])), Some(Some(DnsProvider::Google)));
        assert_eq!(in_use(&settings(vec![None, Some(vec![])])), Some(None));
        assert_eq!(in_use(&settings(vec![Some(vec!["8.8.8.8"]), None])), None);
        assert_eq!(in_use(&settings(vec![Some(vec!["9.9.9.9"])])), None);
        assert_eq!(in_use(&settings(vec![])), None);
    }
}
