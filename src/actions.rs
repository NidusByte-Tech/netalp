//! The operations the app can perform, shared by the CLI and the GUI.

use crate::{backup, diagnose, platform, DnsProvider, ProxyConfig};
use anyhow::{bail, Result};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Flush DNS + release/renew IP.
    QuickFix,
    FlushDns,
    RenewIp,
    /// Turn the connected network adapter off and on (Windows).
    RestartAdapter,
    SetDns(DnsProvider),
    ResetDns,
    SetProxy(ProxyConfig),
    ClearProxy,
    /// Put back the DNS/proxy settings saved before Netalp's first change.
    RestoreBackup,
    Status,
}

impl Action {
    /// Short title for logs and UI, in the current language.
    pub fn title(&self) -> String {
        match self {
            Action::QuickFix => t!("Quick fix (flush DNS + renew IP)", "Hızlı onarım (DNS temizle + IP yenile)"),
            Action::FlushDns => t!("Flush DNS cache", "DNS önbelleği temizleme"),
            Action::RenewIp => t!("Renew IP address", "IP adresi yenileme"),
            Action::RestartAdapter => t!("Restart the network adapter", "Ağ bağdaştırıcısını yeniden başlatma"),
            Action::SetDns(p) => t!("Switch to {}", "{} etkinleştirme", p.name()),
            Action::ResetDns => t!("Set DNS to automatic (DHCP)", "DNS'i otomatik (DHCP) yapma"),
            Action::SetProxy(p) => t!("Set proxy ({}:{})", "Proxy ayarlama ({}:{})", p.host, p.port),
            Action::ClearProxy => t!("Clear proxy", "Proxy temizleme"),
            Action::RestoreBackup => t!("Restore original settings", "Orijinal ayarları geri yükleme"),
            Action::Status => t!("Network status", "Ağ durumu"),
        }
    }

    /// True for actions that change DNS or proxy settings (a backup of the
    /// user's original settings is taken first).
    pub fn changes_settings(&self) -> bool {
        matches!(self, Action::SetDns(_) | Action::ResetDns | Action::SetProxy(_) | Action::ClearProxy)
    }

    /// Runs the action and checks what it did; returns a human-readable log.
    /// An error's first line says what is still wrong.
    pub fn run(&self) -> Result<String> {
        let log = self.apply()?;
        match self.shortfall() {
            Some(why) => bail!("{why}\n\n{log}"),
            None => Ok(log),
        }
    }

    /// What the action left undone although every command succeeded.
    fn shortfall(&self) -> Option<String> {
        // A connection that just came up can take a moment.
        let eventually = |ok: &dyn Fn() -> bool| {
            (0..3).any(|i| {
                if i > 0 {
                    std::thread::sleep(Duration::from_secs(2));
                }
                ok()
            })
        };
        let names = || (!eventually(&|| diagnose::names_resolve() != Some(false))).then_some(());
        match self {
            Action::QuickFix | Action::RenewIp | Action::RestartAdapter => (!eventually(&diagnose::online)).then(|| {
                t!("There's still no internet. Smart repair shows where the connection stops.", "İnternet hâlâ yok. Akıllı onarım bağlantının nerede kesildiğini gösterir.")
            }),
            Action::FlushDns => names().map(|_| t!("The cache was flushed, but names still don't resolve.", "Önbellek temizlendi ama adlar hâlâ çözülmüyor.")),
            Action::ResetDns => names().map(|_| t!("DNS is automatic now, but names still don't resolve.", "DNS artık otomatik ama adlar hâlâ çözülmüyor.")),
            Action::SetDns(p) => {
                let uses = |d: &backup::DnsBackup| d.servers.as_ref().is_some_and(|v| v.iter().any(|s| p.servers().contains(&s.as_str())));
                if backup::capture().is_ok_and(|s| !s.dns.iter().any(uses)) {
                    return Some(t!("The DNS servers didn't change.", "DNS sunucuları değişmedi."));
                }
                names().map(|_| t!("{} is set, but names don't resolve through it. This network may block it.", "{} ayarlandı ama adlar onunla çözülmüyor. Bu ağ engelliyor olabilir.", p.name()))
            }
            Action::ClearProxy => backup::capture()
                .is_ok_and(|s| s.proxy.enabled)
                .then(|| t!("The proxy is still on. Your organization may be setting it.", "Proxy hâlâ açık. Kurumunuz tarafından ayarlanıyor olabilir.")),
            Action::SetProxy(_) | Action::RestoreBackup | Action::Status => None,
        }
    }

    /// Runs the action without checking the connection afterwards, for callers
    /// that do that themselves ([`crate::repair`]).
    pub fn apply(&self) -> Result<String> {
        let backup_note = if self.changes_settings() { Some(backup::ensure()) } else { None };
        let log = match self {
            Action::QuickFix => format!("{}\n\n{}", platform::flush_dns()?, platform::renew_ip()?),
            Action::FlushDns => platform::flush_dns()?,
            Action::RenewIp => platform::renew_ip()?,
            Action::RestartAdapter => platform::restart_adapter()?,
            Action::SetDns(p) => platform::set_dns(p.servers(), p.servers6())?,
            Action::ResetDns => platform::reset_dns()?,
            Action::SetProxy(p) => platform::set_proxy(p)?,
            Action::ClearProxy => platform::clear_proxy()?,
            Action::RestoreBackup => backup::restore()?,
            Action::Status => platform::status()?,
        };
        Ok(match backup_note {
            Some(note) => format!("{note}\n\n{log}"),
            None => log,
        })
    }
}
