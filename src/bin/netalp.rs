//! netalp command-line interface: everything the app does. Commands that
//! change network settings, the hosts file or the firewall need
//! administrator/root rights; reading and History don't.

use clap::{Parser, Subcommand};
use netalp::{elevate, i18n, third_party, wifi, Action, DnsProvider, ProxyConfig};
use std::io::Write;

#[derive(Parser)]
#[command(
    name = "netalp",
    version,
    about = "Flush DNS, renew your IP, switch DNS providers, manage the system proxy and find the clearest Wi-Fi channel",
    after_help = "For the graphical app, run netalp-gui. Commands that change settings need administrator/root rights; reading and history don't.\n\
                  Commands that change the hosts file, the firewall or History ask first; add --yes to skip the question.\n\
                  Output language: --lang en|tr or the NETALP_LANG environment variable (default: en).\n\n\
                  Enjoying Netalp? Buy me a coffee: https://buymeacoffee.com/berksemerci"
)]
struct Cli {
    /// Output language: en (English) or tr (Türkçe)
    #[arg(long, global = true, value_name = "en|tr", value_parser = parse_lang)]
    lang: Option<i18n::Lang>,

    /// Don't ask before changing the hosts file, the firewall or History
    #[arg(short = 'y', long, global = true)]
    yes: bool,

    #[command(subcommand)]
    command: Cmd,
}

fn parse_lang(s: &str) -> Result<i18n::Lang, String> {
    i18n::Lang::from_code(s).ok_or_else(|| format!("unsupported language '{s}' (use en or tr)"))
}

#[derive(Subcommand)]
enum Cmd {
    /// Flush the DNS cache
    Flush,
    /// Release and renew the IP address
    Renew,
    /// Turn the connected network adapter off and on again (Windows)
    RestartAdapter,
    /// Flush DNS and renew the IP address
    All,
    /// Switch the DNS provider
    Dns {
        #[arg(value_enum)]
        provider: DnsProvider,
    },
    /// Set DNS back to automatic (DHCP)
    DnsReset,
    /// Set the system proxy
    ProxySet {
        host: String,
        port: u16,
        /// Addresses that bypass the proxy (comma-separated)
        #[arg(long)]
        bypass: Option<String>,
    },
    /// Clear the system proxy
    ProxyClear,
    /// Show the current network status
    Status,
    /// Check the connection step by step and suggest fixes (Smart repair)
    Check {
        /// Offer to run the suggested fixes
        #[arg(long)]
        fix: bool,
    },
    /// Scan nearby Wi-Fi networks and recommend the clearest channel
    Wifi,
    /// Ping a host: delay, jitter and lost packets
    Ping {
        /// Host name, IPv4 or IPv6 address
        target: String,
        /// Number of pings
        #[arg(short = 'n', long, default_value_t = 10, value_parser = clap::value_parser!(u16).range(1..=500))]
        count: u16,
    },
    /// Compare the speed of your DNS server with Google, Cloudflare and OpenDNS
    DnsBench,
    /// Measure download, upload and latency with Cloudflare's speed test (uses up to about 1.3 GB)
    Speed {
        /// Show saved speed tests instead of running one (needs History on)
        #[arg(long)]
        history: bool,
    },
    /// Show the path (hops) traffic takes to a host
    Trace {
        /// Host name, IPv4 or IPv6 address
        target: String,
    },
    /// Check what your DNS, VPN, proxy and IPv6 settings reveal (on this computer only)
    Privacy,
    /// Show whether the firewall is on and which incoming connections it allows, or turn an app off or on
    Firewall {
        #[command(subcommand)]
        action: Option<FirewallCmd>,
    },
    /// List apps with open network connections (or, with --listening, apps waiting for connections)
    Connections {
        /// Show listening TCP sockets and UDP ports instead
        #[arg(long)]
        listening: bool,
    },
    /// Show download and upload speed of the adapter in use, every second (Ctrl+C stops)
    Live,
    /// Check the Ethernet cable: link speed, duplex and error counters
    Ethernet {
        /// Also watch the error counters for 10 seconds
        #[arg(long)]
        watch: bool,
    },
    /// List devices this computer has seen on the local network (no scan)
    Devices {
        #[command(subcommand)]
        action: Option<DevicesCmd>,
    },
    /// List the entries of the hosts file, or change them
    Hosts {
        #[command(subcommand)]
        action: Option<HostsCmd>,
    },
    /// Show saved History (checks and repairs), or turn saving on or off
    History {
        #[command(subcommand)]
        action: Option<HistoryCmd>,
    },
    /// Show how much data your adapters moved (needs History on)
    Usage {
        /// Number of days: 1 shows today by hour
        #[arg(long, default_value_t = 7, value_parser = clap::value_parser!(u16).range(1..=90))]
        days: u16,
    },
    /// List network adapters with their addresses, MAC, MTU, gateway and DNS
    Adapters {
        /// Also list disconnected and virtual adapters
        #[arg(long)]
        all: bool,
    },
    /// Show the backup of your original DNS/proxy settings
    Backup,
    /// Restore the DNS/proxy settings you had before Netalp changed them
    Restore,
    /// Show the version, license and project links
    About,
    /// Show Netalp's license and third-party notices
    Licenses,
}

#[derive(Subcommand)]
enum DevicesCmd {
    /// Give a device your own name, e.g. 192.168.1.44 "Living room TV"
    Rename {
        /// IP or MAC address, as `netalp devices` lists it
        device: String,
        name: String,
    },
    /// Drop the name you gave; the router's name shows again
    Reset {
        /// IP or MAC address, as `netalp devices` lists it
        device: String,
    },
}

#[derive(Subcommand)]
enum HostsCmd {
    /// Add an entry, e.g. 0.0.0.0 ads.example.com or 192.168.1.20 nas.home
    Add { ip: String, name: String },
    /// Remove a name (the line goes when it has no other names)
    Remove { name: String },
    /// Turn the entries with a name off (commented out, can be turned on again)
    Off { name: String },
    /// Turn the entries with a name on again
    On { name: String },
    /// Put back the hosts file as it was before Netalp's first change
    Restore,
}

#[derive(Subcommand)]
enum HistoryCmd {
    /// Start saving History on this computer (90 days)
    On,
    /// Stop saving and delete everything saved
    Off,
    /// Delete everything saved; saving stays on
    Clear,
    /// Hide the notice about an unreadable history file (the file is kept)
    Dismiss,
}

#[derive(Subcommand)]
enum FirewallCmd {
    /// Stop incoming connections to an app (Windows: its rules are turned off, not deleted; macOS: the app is blocked)
    Off {
        /// App as `netalp firewall` lists it, e.g. node.exe or Spotify
        app: String,
    },
    /// Turn an app's incoming connections back on
    On {
        /// App as `netalp firewall` lists it
        app: String,
    },
    /// List, add, change or delete the port rules Netalp added (Windows, Linux with ufw)
    Port {
        #[command(subcommand)]
        action: Option<PortCmd>,
    },
}

#[derive(Subcommand)]
enum PortCmd {
    /// List the port rules Netalp added, with their numbers
    List,
    /// Add a rule for incoming connections to one or more ports
    Add {
        /// Port, list or range: 25565, 80,443 or 8000-8010
        ports: String,
        /// Name shown in the list (default: "Port <ports>")
        #[arg(long)]
        name: Option<String>,
        /// UDP instead of TCP
        #[arg(long, conflicts_with = "both")]
        udp: bool,
        /// Both TCP and UDP
        #[arg(long)]
        both: bool,
        /// Block instead of allow
        #[arg(long)]
        block: bool,
        /// From anywhere instead of only the local network
        #[arg(long)]
        anywhere: bool,
    },
    /// Change a rule Netalp added (only what you give changes)
    Set {
        /// Number from `netalp firewall port list`
        no: usize,
        /// New port, list or range
        #[arg(long)]
        port: Option<String>,
        /// New name
        #[arg(long)]
        name: Option<String>,
        /// TCP only
        #[arg(long, conflicts_with_all = ["udp", "both"])]
        tcp: bool,
        /// UDP only
        #[arg(long, conflicts_with = "both")]
        udp: bool,
        /// Both TCP and UDP
        #[arg(long)]
        both: bool,
        /// Allow
        #[arg(long, conflicts_with = "block")]
        allow: bool,
        /// Block
        #[arg(long)]
        block: bool,
        /// Only from the local network
        #[arg(long, conflicts_with = "anywhere")]
        local: bool,
        /// From anywhere
        #[arg(long)]
        anywhere: bool,
    },
    /// Delete a rule Netalp added
    Remove {
        /// Number from `netalp firewall port list`
        no: usize,
    },
}

impl Cmd {
    /// The network action for this command (`None` for the Wi-Fi scan,
    /// which returns structured data rather than a log, and for the
    /// read-only `about` / `licenses`).
    fn into_action(self) -> Option<Action> {
        Some(match self {
            Cmd::Flush => Action::FlushDns,
            Cmd::Renew => Action::RenewIp,
            Cmd::RestartAdapter => Action::RestartAdapter,
            Cmd::All => Action::QuickFix,
            Cmd::Dns { provider } => Action::SetDns(provider),
            Cmd::DnsReset => Action::ResetDns,
            Cmd::ProxySet { host, port, bypass } => Action::SetProxy(ProxyConfig { host, port, bypass }),
            Cmd::ProxyClear => Action::ClearProxy,
            Cmd::Status => Action::Status,
            Cmd::Restore => Action::RestoreBackup,
            _ => return None,
        })
    }
}

fn fail(e: impl std::fmt::Display) -> ! {
    eprintln!("\n❌ {}: {e}", netalp::ts("Error", "Hata"));
    std::process::exit(1);
}

/// Exits unless running with administrator/root rights.
fn require_admin() {
    if !elevate::is_elevated() {
        eprintln!(
            "❌ {}\n   {}",
            netalp::ts("This command requires administrator rights.", "Bu komut yönetici yetkisi gerektirir."),
            elevate::how_to_elevate()
        );
        std::process::exit(2);
    }
}

/// Asks a yes/no question (default no); `--yes` answers yes. Without a
/// terminal to ask on, `--yes` is required.
fn confirm(yes: bool, question: &str) -> bool {
    if yes {
        return true;
    }
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() {
        fail(netalp::ts("Add --yes to confirm (there's no terminal to ask on).", "Onaylamak için --yes ekleyin (soru sorulacak bir terminal yok)."));
    }
    print!("{question} [{}] ", netalp::ts("y/N", "e/H"));
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    let ok = matches!(line.trim().to_lowercase().as_str(), "y" | "yes" | "e" | "evet");
    if !ok {
        println!("{}", netalp::ts("Cancelled; nothing was changed.", "Vazgeçildi; hiçbir şey değiştirilmedi."));
    }
    ok
}

/// Saves a finished check or repair to History (when saving is on), like the app does.
fn log_event(kind: netalp::history::Kind, title: &str, ok: bool, detail: &str) {
    netalp::history::add_event(kind, title, ok, detail);
}

/// The CLI command for a suggested fix.
fn fix_command(a: &Action) -> String {
    use clap::ValueEnum;
    match a {
        Action::QuickFix => "netalp all".into(),
        Action::FlushDns => "netalp flush".into(),
        Action::RenewIp => "netalp renew".into(),
        Action::RestartAdapter => "netalp restart-adapter".into(),
        Action::SetDns(p) => format!("netalp dns {}", p.to_possible_value().map(|v| v.get_name().to_string()).unwrap_or_default()),
        Action::ResetDns => "netalp dns-reset".into(),
        Action::SetProxy(p) => format!("netalp proxy-set {} {}", p.host, p.port),
        Action::ClearProxy => "netalp proxy-clear".into(),
        Action::RestoreBackup => "netalp restore".into(),
        Action::Status => "netalp status".into(),
    }
}

fn check_command(fix: bool, yes: bool) {
    use netalp::diagnose::State;
    println!("→ {}", netalp::ts("Checking the connection...", "Bağlantı kontrol ediliyor..."));
    let before = netalp::repair::look().checks;
    let has_fix = |c: &netalp::diagnose::Check| c.state == State::Problem && c.fix.is_some();
    print_checks(&before);
    if !before.iter().any(has_fix) {
        return;
    }
    if !fix {
        println!("{}", netalp::ts("Run the fixes with: netalp check --fix", "Onarımları çalıştırmak için: netalp check --fix"));
        return;
    }
    require_admin();
    let mut tried: Vec<Action> = Vec::new();
    let mut after: Option<netalp::repair::Snapshot> = None;
    while let Some(action) = netalp::repair::next_step(after.as_ref().map_or(&before, |a| &a.checks), None, &tried) {
        tried.push(action.clone());
        if !confirm(yes, &netalp::t!("Run \"{}\"?", "\"{}\" çalıştırılsın mı?", action.title())) {
            // Don't offer the stronger version of a fix that was declined.
            let checks = after.as_ref().map_or(&before, |a| &a.checks);
            tried.extend(checks.iter().filter(|c| c.fix.as_ref() == Some(&action)).filter_map(|c| c.then.clone()));
            continue;
        }
        let title = action.title();
        println!("→ {title}...");
        let (ok, out) = match action.apply() {
            Ok(out) => (true, out),
            Err(e) => (false, format!("{e:#}")),
        };
        log_event(netalp::history::Kind::Repair, &title, ok, &out);
        println!("{out}\n\n→ {}", netalp::ts("Checking again...", "Yeniden kontrol ediliyor..."));
        let now = netalp::repair::look_after(None);
        print_checks(&now.checks);
        after = Some(now);
    }
    let Some(after) = after else { return };
    let (solved, left) = netalp::repair::compare(&before, &after, None);
    let report = netalp::repair::Report { steps: Vec::new(), solved, left, after: None };
    if !report.ok() {
        fail(report.summary());
    }
    println!("✅ {}", report.summary());
}

/// Prints the checks and saves them to History.
fn print_checks(checks: &[netalp::diagnose::Check]) {
    use netalp::diagnose::State;
    let mut out = String::new();
    for c in checks {
        let mark = match c.state {
            State::Ok => "✓",
            State::Problem => "✗",
            State::Skipped => "–",
        };
        out.push_str(&format!("  {mark} {}\n      {}\n", c.title, c.detail));
        if let (State::Problem, Some(f)) = (c.state, &c.fix) {
            out.push_str(&format!("      {} {}\n", netalp::ts("Fix:", "Onarım:"), fix_command(f)));
        }
    }
    let problems = checks.iter().filter(|c| c.state == State::Problem).count();
    out.push_str(&match problems {
        0 => netalp::ts("\nNo problems found.", "\nSorun bulunmadı.").to_string(),
        n => netalp::t!("\n{n} problem(s) found.", "\n{n} sorun bulundu."),
    });
    println!("{out}");
    log_event(
        netalp::history::Kind::Test,
        &netalp::t!("Smart repair checks: {problems} problems", "Akıllı onarım kontrolleri: {problems} sorun"),
        true,
        &checks.iter().map(|c| format!("{:?}  {}: {}", c.state, c.title, c.detail)).collect::<Vec<_>>().join("\n"),
    );
}

/// Runs a network action, prints its log and saves it to History.
fn run_action(action: Action) {
    let title = action.title();
    let kind = if matches!(action, Action::Status) { netalp::history::Kind::Test } else { netalp::history::Kind::Repair };
    println!("→ {title}...");
    match action.run() {
        Ok(out) => {
            log_event(kind, &title, true, &out);
            println!("{out}\n✅ {}", netalp::ts("Done.", "Tamamlandı."));
        }
        Err(e) => {
            log_event(kind, &title, false, &format!("{e:#}"));
            fail(format!("{e:#}"))
        }
    }
}

/// Lists the local devices, or changes the name of one.
fn devices_command(action: Option<DevicesCmd>) -> anyhow::Result<String> {
    use netalp::devices as dv;
    let (device, name) = match action {
        None => return Ok(dv::report(&dv::scan()?)),
        Some(DevicesCmd::Rename { device, name }) => match dv::clean_name(&name) {
            Some(n) => (device, Some(n)),
            None => anyhow::bail!("{}", netalp::ts("Give a name that isn't empty.", "Boş olmayan bir ad verin.")),
        },
        Some(DevicesCmd::Reset { device }) => (device, None),
    };
    // A MAC address is enough by itself: the device may be asleep.
    let mac = match netalp::adapters::normalize_mac(&device) {
        Some(mac) => mac,
        None => dv::scan()?.find(&device).filter(|d| d.can_rename()).and_then(|d| d.mac.clone()).ok_or_else(|| {
            anyhow::anyhow!(netalp::t!("No device to rename at {device}. `netalp devices` lists them.", "{device} adresinde adlandırılabilecek bir cihaz yok. `netalp devices` cihazları listeler."))
        })?,
    };
    dv::set_name(&mac, name.as_deref())?;
    Ok(match name {
        Some(n) => netalp::t!("{mac} is now named {n}.\n", "{mac} artık {n} adıyla görünüyor.\n"),
        None => netalp::t!("The name you gave {mac} was removed.\n", "{mac} için verdiğiniz ad kaldırıldı.\n"),
    })
}

fn hosts_command(action: Option<HostsCmd>, yes: bool) {
    use netalp::hosts;
    let path = hosts::path();
    let Some(action) = action else {
        match hosts::load(&path) {
            Ok((h, _)) => return print_out(&hosts::report(&h, &path)),
            Err(e) => fail(format!("{e:#}")),
        }
    };
    let (title, question, content) = match action {
        HostsCmd::Restore => {
            if !hosts::backup_path(&path).exists() {
                fail(netalp::ts("No original copy has been saved yet.", "Henüz özgün dosyanın kopyası kaydedilmedi."));
            }
            (netalp::ts("Restore the original hosts file", "Özgün hosts dosyasını geri yükle").to_string(), netalp::ts("Put back the hosts file as it was before Netalp's first change?", "Hosts dosyası Netalp'un ilk değişikliğinden önceki haline getirilsin mi?").to_string(), None)
        }
        other => {
            let (mut h, _) = hosts::load(&path).unwrap_or_else(|e| fail(format!("{e:#}")));
            let (title, question) = match &other {
                HostsCmd::Add { ip, name } => {
                    h.add(ip, name).unwrap_or_else(|e| fail(format!("{e:#}")));
                    (netalp::t!("Hosts file: add {name}", "Hosts dosyası: {name} ekle"), netalp::t!("Add \"{ip} {name}\" to the hosts file?", "Hosts dosyasına \"{ip} {name}\" eklensin mi?"))
                }
                HostsCmd::Remove { name } => {
                    h.remove_name(name).unwrap_or_else(|e| fail(format!("{e:#}")));
                    (netalp::t!("Hosts file: remove {name}", "Hosts dosyası: {name} kaldır"), netalp::t!("Remove {name} from the hosts file?", "{name} hosts dosyasından kaldırılsın mı?"))
                }
                HostsCmd::Off { name } | HostsCmd::On { name } => {
                    let on = matches!(other, HostsCmd::On { .. });
                    if h.set_enabled_name(name, on).unwrap_or_else(|e| fail(format!("{e:#}"))) == 0 {
                        println!("{}", if on { netalp::t!("{name} is already on.", "{name} zaten açık.") } else { netalp::t!("{name} is already off.", "{name} zaten kapalı.") });
                        return;
                    }
                    if on {
                        (netalp::t!("Hosts file: turn on {name}", "Hosts dosyası: {name} aç"), netalp::t!("Turn {name} on in the hosts file?", "{name} hosts dosyasında açılsın mı?"))
                    } else {
                        (netalp::t!("Hosts file: turn off {name}", "Hosts dosyası: {name} kapat"), netalp::t!("Turn {name} off in the hosts file?", "{name} hosts dosyasında kapatılsın mı?"))
                    }
                }
                HostsCmd::Restore => unreachable!(),
            };
            (title, question, Some(h.render()))
        }
    };
    require_admin();
    if !confirm(yes, &question) {
        return;
    }
    let res = match &content {
        Some(c) => hosts::save(&path, c),
        None => hosts::restore_original(&path),
    };
    match res {
        Ok(()) => {
            let flush = netalp::platform::flush_dns().unwrap_or_else(|e| format!("{e:#}"));
            let detail = format!("{}\n{flush}", path.display());
            log_event(netalp::history::Kind::Repair, &title, true, &detail);
            println!("{detail}\n✅ {}", netalp::ts("Done.", "Tamamlandı."));
        }
        Err(e) => {
            log_event(netalp::history::Kind::Repair, &title, false, &format!("{e:#}"));
            fail(format!("{e:#}"))
        }
    }
}

/// Notice about a history file that couldn't be read, if not dismissed.
fn bad_history_notice() {
    if let Some(p) = netalp::history::bad_file() {
        println!(
            "⚠ {}\n  {}\n  {}\n",
            netalp::ts("Saved history couldn't be read, so it started fresh.", "Kayıtlı geçmiş okunamadı, yeniden başlatıldı."),
            netalp::t!("The old file was kept: {}", "Eski dosya silinmedi: {}", p.display()),
            netalp::ts("Hide this notice with: netalp history dismiss", "Bu uyarıyı gizlemek için: netalp history dismiss")
        );
    }
}

/// Exits with a hint when History is off.
fn require_history() {
    if !netalp::history::enabled() {
        println!("{}", netalp::ts("History is off. Turn it on with: netalp history on", "Geçmiş kapalı. Açmak için: netalp history on"));
        std::process::exit(0);
    }
}

fn history_command(action: Option<HistoryCmd>, yes: bool) {
    use netalp::history;
    match action {
        None => {
            bad_history_notice();
            if !history::enabled() {
                return require_history();
            }
            let path = history::file_path().map(|p| p.display().to_string()).unwrap_or_default();
            println!("{}\n{path}\n", netalp::ts("History is on: saved on this computer only, for 90 days.", "Geçmiş açık: yalnızca bu bilgisayarda, 90 gün saklanır."));
            print_out(&history::events_report(&history::snapshot(), 20));
        }
        Some(HistoryCmd::On) => {
            history::set_enabled(true);
            println!(
                "{}",
                netalp::ts(
                    "History is on. Saved on this computer only: your checks and repairs, speed test results and, while the app is open, hourly data totals per adapter. Kept 90 days.",
                    "Geçmiş açık. Yalnızca bu bilgisayarda saklanır: kontrolleriniz ve onarımlarınız, hız testi sonuçları ve uygulama açıkken bağdaştırıcı başına saatlik veri toplamları. 90 gün tutulur."
                )
            );
        }
        Some(HistoryCmd::Off) if !history::enabled() => println!("{}", netalp::ts("History is already off.", "Geçmiş zaten kapalı.")),
        Some(HistoryCmd::Off) => {
            if confirm(yes, netalp::ts("Turn History off and delete everything saved?", "Geçmiş kapatılsın ve kaydedilenlerin hepsi silinsin mi?")) {
                history::set_enabled(false);
                println!("{}", netalp::ts("History is off; everything saved was deleted.", "Geçmiş kapalı; kaydedilenlerin hepsi silindi."));
            }
        }
        Some(HistoryCmd::Clear) => {
            if confirm(yes, netalp::ts("Delete everything saved so far? Saving stays on.", "Şimdiye kadar kaydedilenlerin hepsi silinsin mi? Kayıt açık kalır.")) {
                history::clear();
                println!("{}", netalp::ts("History was deleted.", "Geçmiş silindi."));
            }
        }
        Some(HistoryCmd::Dismiss) => {
            history::dismiss_bad();
            println!("{}", netalp::ts("Notice hidden. The old file wasn't deleted.", "Uyarı gizlendi. Eski dosya silinmedi."));
        }
    }
}

fn port_list_text(rules: &[netalp::firewall::PortRule]) -> String {
    if rules.is_empty() {
        return netalp::ts("Netalp hasn't added any port rules. Add one with: netalp firewall port add <port>", "Netalp henüz port kuralı eklemedi. Eklemek için: netalp firewall port add <port>").to_string() + "\n";
    }
    let mut out = String::new();
    for (i, r) in rules.iter().enumerate() {
        let act = if r.spec.allow { netalp::ts("allow", "izin") } else { netalp::ts("block", "engel") };
        out.push_str(&format!("  {:>2}  {:<30} {:<6} {}\n", i + 1, r.spec.name, act, r.detail()));
    }
    out
}

fn port_command(action: PortCmd, yes: bool) {
    use netalp::firewall::{self, PortSpec, Proto};
    if !firewall::ports_supported() {
        // macOS, or Linux without ufw: the platform says why.
        let probe = PortSpec { name: String::new(), ports: String::new(), proto: Proto::Tcp, allow: true, local_only: true };
        fail(netalp::platform::firewall_port_add("", &probe).map_or_else(|e| format!("{e:#}"), |_| String::new()));
    }
    let rules = firewall::port_rules().unwrap_or_else(|e| fail(format!("{e:#}")));
    let pick = |no: usize| rules.get(no.wrapping_sub(1)).cloned().unwrap_or_else(|| fail(netalp::t!("There's no port rule {no} (see: netalp firewall port list).", "{no} numaralı port kuralı yok (bkz. netalp firewall port list).")));
    let show = |s: &PortSpec| {
        let act = if s.allow { netalp::ts("allow", "izin ver") } else { netalp::ts("block", "engelle") };
        format!("{} · {act} · {}", s.name, firewall::PortRule { id: String::new(), spec: s.clone() }.detail())
    };
    let (title, question, work): (String, String, Box<dyn FnOnce() -> anyhow::Result<String>>) = match action {
        PortCmd::List => return print_out(&port_list_text(&rules)),
        PortCmd::Add { ports, name, udp, both, block, anywhere } => {
            let ports = firewall::parse_ports(&ports).unwrap_or_else(|e| fail(format!("{e:#}")));
            let name = firewall::clean_rule_name(name.as_deref().unwrap_or(""), &ports).unwrap_or_else(|e| fail(format!("{e:#}")));
            let spec = PortSpec { name, ports, proto: if both { Proto::Both } else if udp { Proto::Udp } else { Proto::Tcp }, allow: !block, local_only: !anywhere };
            let mut q = netalp::t!("Add the port rule \"{}\"?", "\"{}\" port kuralı eklensin mi?", show(&spec));
            if spec.allow && !spec.local_only {
                q = format!("{}\n{q}", netalp::ts("This opens the port to connections from any network. If your router doesn't forward it, the internet still can't reach it.", "Bu, portu her ağdan gelen bağlantılara açar. Modeminiz bu portu yönlendirmiyorsa internetten yine erişilemez."));
            }
            (netalp::t!("Firewall: add port rule {}", "Güvenlik duvarı: {} port kuralı ekle", spec.name), q, Box::new(move || firewall::add_port_rule(&spec)))
        }
        PortCmd::Set { no, port, name, tcp, udp, both, allow, block, local, anywhere } => {
            let r = pick(no);
            let mut spec = r.spec.clone();
            if let Some(p) = port {
                spec.ports = firewall::parse_ports(&p).unwrap_or_else(|e| fail(format!("{e:#}")));
            }
            if let Some(n) = name {
                spec.name = firewall::clean_rule_name(&n, &spec.ports).unwrap_or_else(|e| fail(format!("{e:#}")));
            }
            if tcp {
                spec.proto = Proto::Tcp;
            } else if udp {
                spec.proto = Proto::Udp;
            } else if both {
                spec.proto = Proto::Both;
            }
            if allow || block {
                spec.allow = allow;
            }
            if local || anywhere {
                spec.local_only = local;
            }
            if spec == r.spec {
                println!("{}", netalp::ts("Nothing to change. Give what to change, e.g. --port 25566.", "Değişecek bir şey yok. Neyin değişeceğini verin, örn. --port 25566."));
                return;
            }
            let q = netalp::t!("Change \"{}\" to \"{}\"?", "\"{}\" kuralı \"{}\" olarak değiştirilsin mi?", show(&r.spec), show(&spec));
            let id = r.id.clone();
            (netalp::t!("Firewall: change port rule {}", "Güvenlik duvarı: {} port kuralını değiştir", spec.name), q, Box::new(move || firewall::update_port_rule(&id, &spec)))
        }
        PortCmd::Remove { no } => {
            let r = pick(no);
            let q = netalp::t!("Delete the port rule \"{}\"?", "\"{}\" port kuralı silinsin mi?", show(&r.spec));
            (netalp::t!("Firewall: delete port rule {}", "Güvenlik duvarı: {} port kuralını sil", r.spec.name), q, Box::new(move || firewall::remove_port_rule(&r.id)))
        }
    };
    require_admin();
    if !confirm(yes, &question) {
        return;
    }
    match work() {
        Ok(msg) => {
            log_event(netalp::history::Kind::Repair, &title, true, &msg);
            println!("{msg}\n✅ {}", netalp::ts("Done.", "Tamamlandı."));
        }
        Err(e) => {
            log_event(netalp::history::Kind::Repair, &title, false, &format!("{e:#}"));
            fail(format!("{e:#}"))
        }
    }
}

fn firewall_command(action: Option<FirewallCmd>, yes: bool) {
    use netalp::firewall;
    let s = firewall::read().unwrap_or_else(|e| fail(format!("{e:#}")));
    let Some(action) = action else {
        let mut out = firewall::report(&s);
        if firewall::ports_supported() {
            if let Ok(p) = firewall::port_rules() {
                if !p.is_empty() {
                    out.push_str(&format!("\n{} ({}):\n{}", netalp::ts("Port rules added by Netalp", "Netalp'un eklediği port kuralları"), p.len(), port_list_text(&p)));
                }
            }
        }
        let off = firewall::turned_off();
        if !off.is_empty() {
            out.push_str(&format!("\n{} ({}):\n", netalp::ts("Turned off by Netalp", "Netalp'un kapattıkları"), off.len()));
            for o in off {
                out.push_str(&format!("  {:<40} {}\n", o.app, netalp::t!("netalp firewall on {}", "netalp firewall on {}", o.app)));
            }
        }
        return print_out(&out);
    };
    if let FirewallCmd::Port { action } = action {
        return port_command(action.unwrap_or(PortCmd::List), yes);
    }
    if !firewall::CAN_CHANGE {
        // Linux: explains which tool to use.
        fail(format!("{:#}", netalp::platform::firewall_app_off("").unwrap_err()));
    }
    let (target, on) = match &action {
        FirewallCmd::Off { app } => (firewall::find_target(&s, app, true).unwrap_or_else(|e| fail(format!("{e:#}"))), false),
        FirewallCmd::On { app } => {
            let t = if cfg!(target_os = "windows") {
                firewall::turned_off().into_iter().map(|o| o.app).find(|a| a.eq_ignore_ascii_case(app) || a.to_lowercase().strip_suffix(".exe") == Some(app.to_lowercase().as_str()))
            } else {
                firewall::find_target(&s, app, false).ok()
            };
            (t.unwrap_or_else(|| fail(netalp::t!("Netalp didn't turn off '{app}' (see: netalp firewall).", "'{app}' Netalp tarafından kapatılmadı (bkz. netalp firewall)."))), true)
        }
        FirewallCmd::Port { .. } => unreachable!("handled above"),
    };
    require_admin();
    let name = firewall::target_name(&target);
    let question = if on {
        netalp::t!("Turn incoming connections to {name} back on?", "{name} uygulamasına gelen bağlantılar yeniden açılsın mı?")
    } else {
        netalp::t!(
            "Stop incoming connections to {name}? Other devices won't be able to connect to it. You can turn it back on any time.",
            "{name} uygulamasına gelen bağlantılar kapatılsın mı? Diğer cihazlar ona bağlanamaz. İstediğiniz zaman yeniden açabilirsiniz."
        )
    };
    if !confirm(yes, &question) {
        return;
    }
    let title = if on { netalp::t!("Firewall: turn on {name}", "Güvenlik duvarı: {name} aç") } else { netalp::t!("Firewall: turn off {name}", "Güvenlik duvarı: {name} kapat") };
    match if on { firewall::turn_on(&target) } else { firewall::turn_off(&target) } {
        Ok(msg) => {
            log_event(netalp::history::Kind::Repair, &title, true, &msg);
            println!("{msg}\n✅ {}", netalp::ts("Done.", "Tamamlandı."));
        }
        Err(e) => {
            log_event(netalp::history::Kind::Repair, &title, false, &format!("{e:#}"));
            fail(format!("{e:#}"))
        }
    }
}

fn wifi_command() {
    println!("→ {}", netalp::ts("Scanning Wi-Fi networks...", "Wi-Fi ağları taranıyor..."));
    match wifi::scan() {
        Ok(Some(scan)) => {
            let rec = wifi::recommend(&scan);
            println!("{}", wifi::report(&scan, &rec));
        }
        Ok(None) => {
            println!("{}", netalp::ts("No Wi-Fi adapter found on this device.", "Bu cihazda Wi-Fi bağdaştırıcısı bulunamadı."));
        }
        Err(e) => fail(format!("{e:#}")),
    }
}

fn ping_command(target: &str, count: usize) {
    use netalp::probe;
    let ip = probe::resolve(target).unwrap_or_else(|e| fail(format!("{e:#}")));
    println!("→ {}", netalp::t!("Pinging {target} ({ip}) {count} times...", "{target} ({ip}) {count} kez ping'leniyor..."));
    let mut replies = Vec::new();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let res = probe::ping(ip, count, &cancel, &mut |i, r| {
        match r {
            Some(ms) => println!("  {:>3}  {}", i + 1, probe::fmt_ms(ms)),
            None => println!("  {:>3}  {}", i + 1, netalp::ts("lost", "kayıp")),
        }
        replies.push(r);
    });
    if let Err(e) = res {
        fail(format!("{e:#}"));
    }
    let report = probe::ping_report(target, ip, &replies);
    log_event(netalp::history::Kind::Test, &netalp::t!("Ping {target}", "Ping {target}"), true, &report);
    // The per-ping lines were already printed; show the summary lines only.
    for line in report.lines().skip(1 + replies.len()) {
        println!("{line}");
    }
}

fn live_command() {
    use netalp::live;
    let adapters = netalp::adapters::read().unwrap_or_else(|e| fail(format!("{e:#}")));
    let Some(a) = adapters.iter().find(|a| a.in_use()) else { fail(netalp::ts("Not connected to a network.", "Bir ağa bağlı değilsiniz.")) };
    let name = live::counter_name(a);
    println!("→ {} ({})", a.name, netalp::ts("Ctrl+C stops", "durdurmak için Ctrl+C"));
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut prev: Option<(std::time::Instant, live::Counter)> = None;
    let res = live::watch(&cancel, &mut |snap| {
        if let Some(cur) = snap.counters.into_iter().find(|c| c.name == name) {
            if let Some((t, p)) = &prev {
                let (rx, tx) = live::rates(p, &cur, snap.at.duration_since(*t).as_secs_f64());
                println!("  ↓ {:>14}   ↑ {:>14}", live::fmt_bps(rx), live::fmt_bps(tx));
            }
            prev = Some((snap.at, cur));
        }
        true
    });
    if let Err(e) = res {
        fail(format!("{e:#}"));
    }
}

fn ethernet_command(watch: bool) {
    use netalp::ethernet;
    let first = ethernet::read().unwrap_or_else(|e| fail(format!("{e:#}")));
    if first.is_empty() {
        println!("{}", netalp::ts("No Ethernet adapter found on this device.", "Bu cihazda Ethernet bağdaştırıcısı bulunamadı."));
        return;
    }
    let later = if watch {
        println!("→ {}", netalp::ts("Watching the counters for 10 seconds...", "Sayaçlar 10 saniye izleniyor..."));
        std::thread::sleep(std::time::Duration::from_secs(10));
        Some(ethernet::read().unwrap_or_else(|e| fail(format!("{e:#}"))))
    } else {
        None
    };
    let blocks: Vec<String> = first
        .iter()
        .map(|l| {
            let now = later.as_ref().and_then(|v| v.iter().find(|x| x.name == l.name));
            let diff = now.map(|n| n.counters.since(&l.counters));
            ethernet::report(now.unwrap_or(l), diff.as_ref())
        })
        .collect();
    print_out(&blocks.join("\n"));
}

fn dns_bench_command() {
    use netalp::dnsbench;
    let servers = dnsbench::servers(&dnsbench::current_dns());
    println!(
        "→ {}",
        netalp::t!(
            "Asking {} DNS servers for {} popular names, {} times each...",
            "{} DNS sunucusuna {} yaygın ad {} kez soruluyor...",
            servers.len(),
            dnsbench::NAMES.len(),
            dnsbench::ROUNDS
        )
    );
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut out = dnsbench::run(&servers, &cancel, &mut |_, _| {}).unwrap_or_else(|e| fail(format!("{e:#}")));
    dnsbench::rank(&mut out);
    println!("{}", dnsbench::report(&out));
}

fn speed_command() {
    use netalp::speedtest::{self, Phase};
    println!(
        "→ {}",
        netalp::ts(
            "Testing with Cloudflare's speed test (speed.cloudflare.com). Depending on your speed this uses about 20 MB to 1.3 GB of data...",
            "Cloudflare hız testiyle ölçülüyor (speed.cloudflare.com). Hızınıza göre yaklaşık 20 MB ile 1,3 GB arası veri kullanır..."
        )
    );
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut shown: Option<Phase> = None;
    let r = speedtest::run(&cancel, &mut |r| {
        if r.phase != shown {
            shown = r.phase;
            match r.phase {
                Some(Phase::Latency) => println!("  {}", netalp::ts("Latency...", "Gecikme...")),
                Some(Phase::Download) => println!("  {}", netalp::ts("Download...", "İndirme...")),
                Some(Phase::Upload) => println!("  {}", netalp::ts("Upload...", "Yükleme...")),
                None => {}
            }
        }
    })
    .unwrap_or_else(|e| fail(format!("{e:#}")));
    let report = speedtest::report(&r);
    speedtest::save_to_history(&r);
    log_event(netalp::history::Kind::Test, netalp::ts("Speed test", "Hız testi"), true, &report);
    println!("\n{report}");
}

fn trace_command(target: &str) {
    use netalp::probe;
    let ip = probe::resolve(target).unwrap_or_else(|e| fail(format!("{e:#}")));
    println!("→ {}", netalp::t!("Tracing the route to {target} ({ip})...", "{target} ({ip}) için yol izleniyor..."));
    let mut hops = Vec::new();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let res = probe::trace(ip, &cancel, &mut |h| {
        println!("{}", probe::trace_report(target, ip, std::slice::from_ref(&h)).lines().nth(1).unwrap_or(""));
        hops.push(h);
    });
    if let Err(e) = res {
        fail(format!("{e:#}"));
    }
    if !hops.iter().any(|h| h.reached) {
        println!("{}", netalp::ts("The target wasn't reached.", "Hedefe ulaşılamadı."));
    }
    log_event(netalp::history::Kind::Test, &netalp::t!("Traceroute {target}", "Traceroute {target}"), true, &probe::trace_report(target, ip, &hops));
}

fn adapters_command(all: bool) {
    let list = match netalp::adapters::read() {
        Ok(l) => l,
        Err(e) => fail(format!("{e:#}")),
    };
    let shown: Vec<_> = list.iter().filter(|a| all || (a.up && !a.is_virtual)).collect();
    if shown.is_empty() {
        println!("{}", netalp::ts("No connected network adapters.", "Bağlı ağ bağdaştırıcısı yok."));
    }
    let blocks: Vec<String> = shown.iter().map(|a| a.details()).collect();
    print_out(&blocks.join("
"));
    let hidden = list.len() - shown.len();
    if hidden > 0 {
        println!(
            "
{}",
            netalp::t!(
                "{hidden} disconnected or virtual adapter(s) hidden; show them with: netalp adapters --all",
                "{hidden} bağlı olmayan veya sanal bağdaştırıcı gizlendi; göstermek için: netalp adapters --all"
            )
        );
    }
}

fn backup_command() {
    match netalp::backup::load() {
        Some(b) => println!(
            "{}\n{}\n\n{}",
            netalp::t!("Original settings saved on {}:", "{} tarihinde kaydedilen orijinal ayarlar:", b.created),
            b.summary(),
            netalp::ts("Restore them with: netalp restore", "Geri yüklemek için: netalp restore")
        ),
        None => println!(
            "{}",
            netalp::ts(
                "No backup yet. Netalp saves your current DNS and proxy settings before its first change.",
                "Henüz yedek yok. Netalp, ilk değişiklikten önce mevcut DNS ve proxy ayarlarınızı kaydeder."
            )
        ),
    }
}

/// Prints to stdout, ignoring a closed pipe (e.g. `netalp licenses | more`).
fn print_out(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
}

fn about_command() {
    let v = env!("CARGO_PKG_VERSION");
    let n = third_party::components().len();
    let rows = [
        (netalp::ts("License", "Lisans"), format!("{} ({})", third_party::APP_LICENSE, netalp::ts("free software, no warranty", "özgür yazılım, garanti verilmez"))),
        (
            netalp::ts("Third-party", "Üçüncü taraf"),
            netalp::t!(
                "{n} components, each under its own license (netalp licenses)",
                "{n} bileşen, her biri kendi lisansıyla (netalp licenses)"
            ),
        ),
        (netalp::ts("Source code", "Kaynak kod"), third_party::REPOSITORY_URL.to_string()),
        (netalp::ts("Report an issue", "Sorun bildir"), third_party::ISSUES_URL.to_string()),
        (netalp::ts("Privacy policy", "Gizlilik politikası"), third_party::PRIVACY_URL.to_string()),
        (netalp::ts("Buy me a coffee", "Kahve ısmarla"), netalp::DONATE_URL.to_string()),
    ];
    let w = rows.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0);
    let mut out = format!(
        "Netalp {v} ({})\n{}\n\n",
        netalp::os_name(),
        netalp::ts(
            "Flush DNS, renew your IP, switch DNS providers, manage the system proxy and find the clearest Wi-Fi channel.",
            "DNS önbelleğini temizleyin, IP adresini yenileyin, DNS sağlayıcısını değiştirin, sistem proxy'sini yönetin ve en boş Wi-Fi kanalını bulun."
        )
    );
    for (k, val) in rows {
        out.push_str(&format!("  {k:<w$}  {val}\n"));
    }
    out.push_str(&format!(
        "\n{}\n",
        netalp::ts(
            "Netalp works entirely on your computer: no account, no telemetry, no analytics.",
            "Netalp tamamen bilgisayarınızda çalışır: hesap, telemetri veya analiz yok."
        )
    ));
    print_out(&out);
}

fn main() {
    let cli = Cli::parse();
    // --lang wins; otherwise NETALP_LANG / saved preference / English.
    match cli.lang {
        Some(l) => i18n::set_lang(l),
        None => {
            i18n::init();
        }
    }

    // Read-only commands work without administrator rights.
    match cli.command {
        Cmd::About => return about_command(),
        Cmd::Licenses => return print_out(&third_party::notices_text()),
        Cmd::Adapters { all } => return adapters_command(all),
        Cmd::Ping { target, count } => return ping_command(&target, count as usize),
        Cmd::Trace { target } => return trace_command(&target),
        Cmd::DnsBench => return dns_bench_command(),
        Cmd::Speed { history: false } => return speed_command(),
        Cmd::Speed { history: true } => {
            bad_history_notice();
            require_history();
            return print_out(&netalp::history::speeds_report(&netalp::history::snapshot()));
        }
        Cmd::Usage { days } => {
            bad_history_notice();
            require_history();
            return print_out(&netalp::history::usage_report(&netalp::history::snapshot(), days as i64));
        }
        Cmd::History { action } => return history_command(action, cli.yes),
        Cmd::Check { fix } => return check_command(fix, cli.yes),
        Cmd::Firewall { action } => return firewall_command(action, cli.yes),
        Cmd::Hosts { action } => return hosts_command(action, cli.yes),
        Cmd::Ethernet { watch } => return ethernet_command(watch),
        Cmd::Live => return live_command(),
        Cmd::Privacy => match netalp::privacy::read() {
            Ok(i) => {
                print_out(&netalp::privacy::report(&i));
                return;
            }
            Err(e) => fail(format!("{e:#}")),
        },
        Cmd::Connections { listening } => match netalp::connections::read() {
            Ok(c) => {
                print_out(&netalp::connections::report(&c, listening));
                return;
            }
            Err(e) => fail(format!("{e:#}")),
        },
        Cmd::Devices { action } => match devices_command(action) {
            Ok(text) => return print_out(&text),
            Err(e) => fail(format!("{e:#}")),
        },
        _ => {}
    }

    require_admin();

    if matches!(cli.command, Cmd::Backup) {
        return backup_command();
    }
    let Some(action) = cli.command.into_action() else {
        wifi_command();
        return;
    };
    run_action(action);
}
