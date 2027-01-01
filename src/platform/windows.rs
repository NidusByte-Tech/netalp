//! Windows implementation: ipconfig, netsh, reg and PowerShell.

use crate::cmd::{exists, run, run_lenient};
use crate::ts;
use anyhow::{bail, Result};
use std::process::Stdio;
use std::time::{Duration, Instant};

const INET_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";

/// `net session` only succeeds in an elevated (administrator) process.
pub fn is_elevated() -> bool {
    let ok = |prog: &str, args: &[&str]| {
        crate::cmd::command(prog)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    };
    ok("net", &["session"]) || ok("fltmc", &[])
}

pub fn flush_dns() -> Result<String> {
    let mut log = String::from(ts(
        "→ Flushing the DNS cache (ipconfig /flushdns)...\n",
        "→ DNS önbelleği temizleniyor (ipconfig /flushdns)...\n",
    ));
    log.push_str(&run("ipconfig", &["/flushdns"])?);
    log.push_str(ts(
        "\n→ Re-registering DNS records (ipconfig /registerdns, optional)...\n",
        "\n→ DNS kayıtları yenileniyor (ipconfig /registerdns, isteğe bağlı)...\n",
    ));
    log.push_str(&run_lenient("ipconfig", &["/registerdns"]));
    Ok(log)
}

/// Names of the adapters whose address comes from DHCP and is worth renewing:
/// the ones in use, or else the connected ones that got no address.
fn lease_targets(list: &[crate::adapters::Adapter]) -> Vec<String> {
    let leased = |a: &&crate::adapters::Adapter| a.dhcp != Some(false);
    let used: Vec<_> = list.iter().filter(|a| a.in_use()).collect();
    if used.is_empty() {
        list.iter().filter(|a| a.up && !a.is_virtual).filter(leased).map(|a| a.name.clone()).collect()
    } else {
        used.into_iter().filter(leased).map(|a| a.name.clone()).collect()
    }
}

/// True once one of `names` has an address and a way out.
fn has_address(list: &[crate::adapters::Adapter], names: &[String]) -> bool {
    list.iter().any(|a| names.contains(&a.name) && a.in_use() && !a.ipv4.is_empty())
}

/// Waits until one of `names` has an address from the router.
fn wait_for_address(names: &[String], limit: Duration) -> bool {
    let start = Instant::now();
    loop {
        if adapters().is_ok_and(|l| has_address(&l, names)) {
            return true;
        }
        if start.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Renews the address of the adapter in use. Fails when that adapter has no
/// address afterwards, whatever `ipconfig` said.
pub fn renew_ip() -> Result<String> {
    let before = adapters()?;
    let names = lease_targets(&before);
    if names.is_empty() {
        match before.iter().find(|a| a.in_use()) {
            Some(a) => bail!("{}", t!("{} uses a fixed IP address, so there's nothing to renew.", "{} sabit IP adresi kullanıyor, yenilenecek bir şey yok.", a.name)),
            None => bail!("{}", ts("No adapter is connected to a network.", "Hiçbir bağdaştırıcı bir ağa bağlı değil.")),
        }
    }
    let mut log = String::new();
    for name in &names {
        log.push_str(&t!(
            "→ '{name}': releasing the IP address (ipconfig /release)...\n",
            "→ '{name}': IP adresi bırakılıyor (ipconfig /release)...\n"
        ));
        // Fails when there is no address to release: fine.
        push_nonempty(&mut log, &run_lenient("ipconfig", &["/release", name]));
        log.push_str(&t!(
            "→ '{name}': obtaining a new IP address (ipconfig /renew)...\n",
            "→ '{name}': yeni IP adresi alınıyor (ipconfig /renew)...\n"
        ));
        push_nonempty(&mut log, &run_lenient("ipconfig", &["/renew", name]));
    }
    if !wait_for_address(&names, Duration::from_secs(10)) {
        bail!("{}\n{log}", no_address(&names));
    }
    Ok(log)
}

fn no_address(names: &[String]) -> String {
    let names = names.join(", ");
    t!("The router gave {names} no IP address.", "Modem, {names} için IP adresi vermedi.")
}

/// Turns the connected network card off and on again, as unplugging it would.
pub fn restart_adapter() -> Result<String> {
    let list = adapters()?;
    let cards: Vec<_> = list.iter().filter(|a| a.up && !a.is_virtual).collect();
    let used: Vec<_> = cards.iter().copied().filter(|a| a.in_use()).collect();
    let names: Vec<String> = (if used.is_empty() { cards } else { used }).into_iter().map(|a| a.name.clone()).collect();
    if names.is_empty() {
        bail!("{}", ts("No adapter is connected to a network.", "Hiçbir bağdaştırıcı bir ağa bağlı değil."));
    }
    let mut log = String::new();
    for name in &names {
        log.push_str(&t!("→ '{name}': turning the adapter off and on...\n", "→ '{name}': bağdaştırıcı kapatılıp açılıyor...\n"));
        let script = format!("Get-NetAdapter | Where-Object Name -eq {} | Restart-NetAdapter -Confirm:$false -ErrorAction Stop", ps_quote(name));
        push_nonempty(&mut log, &run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script])?);
    }
    // A virtual switch (Hyper-V) keeps the address on its own adapter.
    let all: Vec<String> = list.iter().filter(|a| a.up).map(|a| a.name.clone()).collect();
    if !wait_for_address(&all, Duration::from_secs(30)) {
        bail!("{}\n{log}", no_address(&names));
    }
    Ok(log)
}

/// Sets the DNS servers of one adapter for one IP version; `None` = automatic.
fn set_dns_one(version: &str, name: &str, servers: Option<&[String]>) -> Result<String> {
    let name_arg = format!("name={name}");
    let mut log = String::new();
    match servers {
        Some([primary, rest @ ..]) => {
            let out = run(
                "netsh",
                &["interface", version, "set", "dnsservers", &name_arg, "static", primary, "primary", "validate=no"],
            )?;
            push_nonempty(&mut log, &out);
            for (i, srv) in rest.iter().enumerate() {
                let index = format!("index={}", i + 2);
                let out = run("netsh", &["interface", version, "add", "dnsservers", &name_arg, srv, &index, "validate=no"])?;
                push_nonempty(&mut log, &out);
            }
        }
        _ => {
            let out = run("netsh", &["interface", version, "set", "dnsservers", &name_arg, "source=dhcp"])?;
            push_nonempty(&mut log, &out);
        }
    }
    Ok(log)
}

/// True if the adapter reaches the internet over IPv6. Windows then asks its
/// IPv6 DNS servers too, so changing only the IPv4 ones changes little.
fn uses_ipv6(a: &crate::adapters::Adapter) -> bool {
    a.gateways.iter().any(|g| g.contains(':')) && a.ipv6.iter().any(|ip| ip.starts_with('2') || ip.starts_with('3'))
}

pub fn set_dns(servers: &[&str], servers6: &[&str]) -> Result<String> {
    if servers.is_empty() {
        bail!("{}", ts("No DNS server specified", "DNS sunucusu belirtilmedi"));
    }
    let v4: Vec<String> = servers.iter().map(|s| s.to_string()).collect();
    let v6: Vec<String> = servers6.iter().map(|s| s.to_string()).collect();
    let known = adapters().unwrap_or_default();
    change_dns(|name| {
        let mut log = t!("→ '{name}': DNS {}\n", "→ '{name}': DNS {}\n", v4.join(", "));
        log.push_str(&set_dns_one("ipv4", name, Some(&v4))?);
        if !v6.is_empty() && known.iter().any(|a| a.name == name && uses_ipv6(a)) {
            log.push_str(&t!("→ '{name}': IPv6 DNS {}\n", "→ '{name}': IPv6 DNS {}\n", v6.join(", ")));
            log.push_str(&set_dns_one("ipv6", name, Some(&v6))?);
        }
        Ok(log)
    }, &known)
}

pub fn reset_dns() -> Result<String> {
    let known = adapters().unwrap_or_default();
    let (now, _) = read_network_settings().unwrap_or_default();
    change_dns(|name| {
        let mut log = t!(
            "→ '{name}': setting DNS to automatic (DHCP)\n",
            "→ '{name}': DNS otomatik (DHCP) yapılıyor\n"
        );
        log.push_str(&set_dns_one("ipv4", name, None)?);
        if now.iter().any(|d| d.interface == name && dns6_of(d).is_some_and(|v| !v.is_empty())) {
            log.push_str(&set_dns_one("ipv6", name, None)?);
        }
        Ok(log)
    }, &known)
}

/// Applies `change` to every connected adapter, then flushes the cache. One
/// that fails doesn't stop the others; the whole fails only if an adapter that
/// carries the internet connection couldn't be changed, or none could.
fn change_dns(change: impl Fn(&str) -> Result<String>, known: &[crate::adapters::Adapter]) -> Result<String> {
    let mut log = String::new();
    let (mut done, mut failed) = (0, Vec::new());
    for name in active_interfaces()? {
        match change(&name) {
            Ok(out) => {
                done += 1;
                log.push_str(&out);
            }
            Err(e) => {
                log.push_str(&format!("  ✗ '{name}': {e:#}\n"));
                failed.push(name);
            }
        }
    }
    let in_use = |n: &String| known.iter().any(|a| a.in_use() && a.name == *n);
    if done == 0 || failed.iter().any(in_use) {
        bail!("{}\n{log}", t!("The DNS servers of {} couldn't be changed.", "{} için DNS sunucuları değiştirilemedi.", failed.join(", ")));
    }
    log.push_str(&flush_dns()?);
    Ok(log)
}

pub fn set_proxy(p: &crate::ProxyConfig) -> Result<String> {
    let server = format!("{}:{}", p.host, p.port);
    let mut bypass: Vec<String> = p
        .bypass
        .as_deref()
        .unwrap_or("")
        .split([',', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    if !bypass.iter().any(|b| b.eq_ignore_ascii_case("<local>")) {
        bypass.push("<local>".to_string());
    }
    let bypass = bypass.join(";");

    let mut log = t!(
        "→ Setting the user proxy (WinINet): {server}\n",
        "→ Kullanıcı proxy'si ayarlanıyor (WinINet): {server}\n"
    );
    reg_set("ProxyEnable", "REG_DWORD", "1")?;
    reg_set("ProxyServer", "REG_SZ", &server)?;
    reg_set("ProxyOverride", "REG_SZ", &bypass)?;
    log.push_str(&format!("  ProxyEnable=1, ProxyServer={server}, ProxyOverride={bypass}\n"));
    announce_proxy_change();

    log.push_str(ts(
        "→ Setting the WinHTTP proxy (requires administrator, optional)...\n",
        "→ WinHTTP proxy'si ayarlanıyor (yönetici gerekir, isteğe bağlı)...\n",
    ));
    let ps = format!("proxy-server={server}");
    let bl = format!("bypass-list={bypass}");
    log.push_str(&run_lenient("netsh", &["winhttp", "set", "proxy", &ps, &bl]));
    log.push_str(ts(
        "\nℹ️  Open apps (browsers, etc.) pick up the new proxy setting when restarted.",
        "\nℹ️  Açık uygulamalar (tarayıcılar vb.) yeni proxy ayarını yeniden başlatıldıklarında alır.",
    ));
    Ok(log)
}

pub fn clear_proxy() -> Result<String> {
    let mut log = String::from(ts(
        "→ Disabling the user proxy (WinINet)...\n",
        "→ Kullanıcı proxy'si kapatılıyor (WinINet)...\n",
    ));
    reg_set("ProxyEnable", "REG_DWORD", "0")?;
    // AutoConfigURL (a proxy script) keeps a proxy in use even with ProxyEnable=0.
    for v in ["ProxyServer", "ProxyOverride", "AutoConfigURL"] {
        reg_set_or_delete(v, None)?;
    }
    log.push_str("  ProxyEnable=0; ProxyServer, ProxyOverride, AutoConfigURL: -\n");
    announce_proxy_change();
    log.push_str(ts(
        "→ Resetting the WinHTTP proxy (optional)...\n",
        "→ WinHTTP proxy'si sıfırlanıyor (isteğe bağlı)...\n",
    ));
    log.push_str(&run_lenient("netsh", &["winhttp", "reset", "proxy"]));
    log.push_str(ts(
        "\nℹ️  Open apps pick up the change when restarted.",
        "\nℹ️  Açık uygulamalar değişikliği yeniden başlatıldıklarında alır.",
    ));
    Ok(log)
}

pub fn status() -> Result<String> {
    let mut log = String::from(ts("=== Network configuration ===\n", "=== Ağ yapılandırması ===\n"));
    if exists("powershell") {
        log.push_str(&run_lenient(
            "powershell",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                ts(
                    "Get-NetIPConfiguration | ForEach-Object { \
                       'Interface : ' + $_.InterfaceAlias; \
                       'IPv4      : ' + ($_.IPv4Address.IPAddress -join ', '); \
                       'Gateway   : ' + ($_.IPv4DefaultGateway.NextHop -join ', '); \
                       'DNS       : ' + (($_.DNSServer | Where-Object AddressFamily -eq 2).ServerAddresses -join ', '); \
                       '' }",
                    "Get-NetIPConfiguration | ForEach-Object { \
                       'Arayüz    : ' + $_.InterfaceAlias; \
                       'IPv4      : ' + ($_.IPv4Address.IPAddress -join ', '); \
                       'Ağ geçidi : ' + ($_.IPv4DefaultGateway.NextHop -join ', '); \
                       'DNS       : ' + (($_.DNSServer | Where-Object AddressFamily -eq 2).ServerAddresses -join ', '); \
                       '' }",
                ),
            ],
        ));
    } else {
        log.push_str(&run_lenient("netsh", &["interface", "ipv4", "show", "config"]));
    }
    log.push_str(ts(
        "\n\n=== User proxy (WinINet) ===\n",
        "\n\n=== Kullanıcı proxy'si (WinINet) ===\n",
    ));
    for v in ["ProxyEnable", "ProxyServer", "ProxyOverride"] {
        match run("reg", &["query", INET_KEY, "/v", v]) {
            Ok(out) => {
                let line = out.lines().find(|l| l.trim_start().starts_with(v)).unwrap_or("");
                log.push_str(&format!("{}\n", line.trim()));
            }
            Err(_) => log.push_str(&t!("{v}: (not set)\n", "{v}: (ayarlı değil)\n")),
        }
    }
    log.push_str(ts("\n=== WinHTTP proxy ===\n", "\n=== WinHTTP proxy'si ===\n"));
    log.push_str(&run_lenient("netsh", &["winhttp", "show", "proxy"]));
    Ok(log)
}

// ---------- helpers ----------

/// Tells running programs to read the proxy settings again. Without this they
/// keep using the old ones until they restart.
fn announce_proxy_change() {
    #[link(name = "wininet")]
    extern "system" {
        fn InternetSetOptionW(session: *mut std::ffi::c_void, option: u32, buffer: *mut std::ffi::c_void, len: u32) -> i32;
    }
    const REFRESH: u32 = 37;
    const SETTINGS_CHANGED: u32 = 39;
    for option in [SETTINGS_CHANGED, REFRESH] {
        // SAFETY: documented use for both options: no session, no buffer.
        unsafe { InternetSetOptionW(std::ptr::null_mut(), option, std::ptr::null_mut(), 0) };
    }
}

fn reg_set(value: &str, kind: &str, data: &str) -> Result<()> {
    run("reg", &["add", INET_KEY, "/v", value, "/t", kind, "/d", data, "/f"])?;
    Ok(())
}

fn push_nonempty(log: &mut String, out: &str) {
    if !out.trim().is_empty() {
        log.push_str("  ");
        log.push_str(out.trim());
        log.push('\n');
    }
}

/// Names of connected (Up) network adapters. PowerShell first (locale
/// independent), then falls back to parsing `netsh interface ipv4 show interfaces`.
fn active_interfaces() -> Result<Vec<String>> {
    let ps = run(
        "powershell",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-NetAdapter | Where-Object Status -eq 'Up' | Select-Object -ExpandProperty Name",
        ],
    );
    let mut names: Vec<String> = match ps {
        Ok(out) => out
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect(),
        Err(_) => Vec::new(),
    };
    if names.is_empty() {
        names = netsh_interfaces()?;
    }
    if names.is_empty() {
        bail!(
            "{}",
            ts("No connected (active) network adapter found", "Bağlı (etkin) ağ bağdaştırıcısı bulunamadı")
        );
    }
    Ok(names)
}

/// Parses rows like: `  12  25  1500  connected  Wi-Fi`.
fn netsh_interfaces() -> Result<Vec<String>> {
    let out = run("netsh", &["interface", "ipv4", "show", "interfaces"])?;
    let mut names = Vec::new();
    for line in out.lines() {
        let tok: Vec<&str> = line.split_whitespace().collect();
        if tok.len() < 5 || !tok[..3].iter().all(|t| t.parse::<u64>().is_ok()) {
            continue;
        }
        let state = tok[3].to_lowercase();
        // "connected" (EN) or "bağlı" (TR; may be garbled by the OEM codepage).
        let connected = state == "connected" || (state.starts_with("ba") && state.chars().count() <= 5);
        let name = tok[4..].join(" ");
        if connected && !name.to_lowercase().contains("loopback") {
            names.push(name);
        }
    }
    Ok(names)
}

// ------------------------------------------------------------------ Wi-Fi

/// Scans nearby Wi-Fi networks through the native WLAN API (wlanapi.dll), so
/// nothing depends on localized `netsh` output. `Ok(None)` = no Wi-Fi
/// adapter or the WLAN service is not running.
pub fn wifi_scan() -> Result<Option<crate::wifi::WifiScan>> {
    wlan::scan()
}

/// Minimal FFI bindings for wlanapi.dll plus the scan logic.
mod wlan {
    use crate::wifi::{band_from_freq_mhz, channel_from_freq_mhz, WifiNetwork, WifiScan};
    use anyhow::{anyhow, Result};
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::ptr;

    type Handle = *mut c_void;

    const ERROR_SUCCESS: u32 = 0;
    const ERROR_ACCESS_DENIED: u32 = 5;
    const ERROR_NOT_READY: u32 = 21;
    const ERROR_NOT_SUPPORTED: u32 = 50;
    const ERROR_SERVICE_NOT_ACTIVE: u32 = 1062;
    const ERROR_SERVICE_DOES_NOT_EXIST: u32 = 1060;
    const ERROR_SERVICE_DISABLED: u32 = 1058;
    const ERROR_NDIS_DOT11_POWER_STATE_INVALID: u32 = 0x8034_2002;

    const DOT11_BSS_TYPE_ANY: u32 = 3;
    const WLAN_INTF_OPCODE_RADIO_STATE: u32 = 4;
    const WLAN_INTF_OPCODE_CURRENT_CONNECTION: u32 = 7;
    const WLAN_INTERFACE_STATE_NOT_READY: u32 = 0;
    const WLAN_INTERFACE_STATE_CONNECTED: u32 = 1;
    const DOT11_RADIO_STATE_OFF: u32 = 2;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    /// DOT11_SSID (36 bytes).
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Dot11Ssid {
        len: u32,
        ssid: [u8; 32],
    }

    /// WLAN_INTERFACE_INFO (532 bytes).
    #[repr(C)]
    struct InterfaceInfo {
        guid: Guid,
        description: [u16; 256],
        state: u32,
    }

    /// WLAN_INTERFACE_INFO_LIST; `items` is a variable-length array.
    #[repr(C)]
    struct InterfaceInfoList {
        count: u32,
        index: u32,
        items: [InterfaceInfo; 1],
    }

    /// WLAN_RATE_SET (256 bytes).
    #[repr(C)]
    struct RateSet {
        len: u32,
        rates: [u16; 126],
    }

    /// WLAN_BSS_ENTRY (360 bytes, 8-byte aligned).
    #[repr(C)]
    struct BssEntry {
        ssid: Dot11Ssid,
        phy_id: u32,
        bssid: [u8; 6],
        bss_type: u32,
        phy_type: u32,
        rssi: i32,
        link_quality: u32,
        in_reg_domain: u8,
        beacon_period: u16,
        timestamp: u64,
        host_timestamp: u64,
        capability: u16,
        ch_center_frequency_khz: u32,
        rate_set: RateSet,
        ie_offset: u32,
        ie_size: u32,
    }

    /// WLAN_BSS_LIST; `items` is a variable-length array.
    #[repr(C)]
    struct BssList {
        total_size: u32,
        count: u32,
        items: [BssEntry; 1],
    }

    /// WLAN_ASSOCIATION_ATTRIBUTES (68 bytes).
    #[repr(C)]
    struct AssociationAttributes {
        ssid: Dot11Ssid,
        bss_type: u32,
        bssid: [u8; 6],
        phy_type: u32,
        phy_index: u32,
        signal_quality: u32,
        rx_rate: u32,
        tx_rate: u32,
    }

    /// WLAN_SECURITY_ATTRIBUTES (16 bytes).
    #[repr(C)]
    struct SecurityAttributes {
        security_enabled: i32,
        one_x_enabled: i32,
        auth_algorithm: u32,
        cipher_algorithm: u32,
    }

    /// WLAN_CONNECTION_ATTRIBUTES (604 bytes).
    #[repr(C)]
    struct ConnectionAttributes {
        state: u32,
        mode: u32,
        profile_name: [u16; 256],
        association: AssociationAttributes,
        security: SecurityAttributes,
    }

    /// WLAN_PHY_RADIO_STATE.
    #[repr(C)]
    struct PhyRadioState {
        phy_index: u32,
        software: u32,
        hardware: u32,
    }

    /// WLAN_RADIO_STATE.
    #[repr(C)]
    struct RadioState {
        count: u32,
        phys: [PhyRadioState; 64],
    }

    /// WLAN_AVAILABLE_NETWORK (628 bytes).
    #[repr(C)]
    struct AvailableNetwork {
        profile_name: [u16; 256],
        ssid: Dot11Ssid,
        bss_type: u32,
        bssid_count: u32,
        connectable: i32,
        not_connectable_reason: u32,
        phy_type_count: u32,
        phy_types: [u32; 8],
        more_phy_types: i32,
        signal_quality: u32,
        security_enabled: i32,
        auth_algorithm: u32,
        cipher_algorithm: u32,
        flags: u32,
        reserved: u32,
    }

    /// WLAN_AVAILABLE_NETWORK_LIST; `items` is a variable-length array.
    #[repr(C)]
    struct AvailableNetworkList {
        count: u32,
        index: u32,
        items: [AvailableNetwork; 1],
    }

    const _: () = {
        assert!(std::mem::size_of::<Guid>() == 16);
        assert!(std::mem::size_of::<Dot11Ssid>() == 36);
        assert!(std::mem::size_of::<InterfaceInfo>() == 532);
        assert!(std::mem::size_of::<BssEntry>() == 360);
        assert!(std::mem::offset_of!(BssList, items) == 8);
        assert!(std::mem::size_of::<ConnectionAttributes>() == 604);
        assert!(std::mem::size_of::<AvailableNetwork>() == 628);
    };

    #[link(name = "wlanapi")]
    extern "system" {
        fn WlanOpenHandle(client_version: u32, reserved: *mut c_void, negotiated: *mut u32, handle: *mut Handle) -> u32;
        fn WlanCloseHandle(handle: Handle, reserved: *mut c_void) -> u32;
        fn WlanEnumInterfaces(handle: Handle, reserved: *mut c_void, list: *mut *mut InterfaceInfoList) -> u32;
        fn WlanScan(
            handle: Handle,
            guid: *const Guid,
            ssid: *const Dot11Ssid,
            ie_data: *const c_void,
            reserved: *mut c_void,
        ) -> u32;
        fn WlanGetNetworkBssList(
            handle: Handle,
            guid: *const Guid,
            ssid: *const Dot11Ssid,
            bss_type: u32,
            security_enabled: i32,
            reserved: *mut c_void,
            list: *mut *mut BssList,
        ) -> u32;
        fn WlanQueryInterface(
            handle: Handle,
            guid: *const Guid,
            opcode: u32,
            reserved: *mut c_void,
            data_size: *mut u32,
            data: *mut *mut c_void,
            value_type: *mut u32,
        ) -> u32;
        fn WlanGetAvailableNetworkList(
            handle: Handle,
            guid: *const Guid,
            flags: u32,
            reserved: *mut c_void,
            list: *mut *mut AvailableNetworkList,
        ) -> u32;
        fn WlanFreeMemory(memory: *mut c_void);
    }

    /// Closes the client handle on drop.
    struct Client(Handle);

    impl Drop for Client {
        fn drop(&mut self) {
            // SAFETY: the handle came from a successful WlanOpenHandle and is
            // closed exactly once.
            unsafe { WlanCloseHandle(self.0, ptr::null_mut()) };
        }
    }

    /// Frees a WLAN-API-allocated buffer on drop.
    struct WlanBuf<T>(*mut T);

    impl<T> WlanBuf<T> {
        fn null() -> Self {
            WlanBuf(ptr::null_mut())
        }
    }

    impl<T> Drop for WlanBuf<T> {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: the pointer was returned by a WLAN API call and is
                // freed exactly once.
                unsafe { WlanFreeMemory(self.0.cast()) };
            }
        }
    }

    /// Variable-length array that follows a list header.
    ///
    /// SAFETY (caller): `first` points at the first of `count` valid,
    /// initialized elements living as long as `'a`.
    unsafe fn items<'a, T>(first: *const T, count: u32) -> &'a [T] {
        if count == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(first, count as usize)
        }
    }

    fn utf16(buf: &[u16]) -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }

    fn ssid_string(s: &Dot11Ssid) -> String {
        let len = (s.len as usize).min(s.ssid.len());
        String::from_utf8_lossy(&s.ssid[..len]).into_owned()
    }

    fn mac(b: &[u8; 6]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(":")
    }

    /// Short name for DOT11_AUTH_ALGORITHM / DOT11_CIPHER_ALGORITHM.
    fn security_name(auth: u32, cipher: u32) -> Option<&'static str> {
        const CIPHER_WEP40: u32 = 0x01;
        const CIPHER_WEP104: u32 = 0x05;
        const CIPHER_WEP: u32 = 0x101;
        Some(match auth {
            1 if matches!(cipher, CIPHER_WEP40 | CIPHER_WEP104 | CIPHER_WEP) => "WEP",
            1 => "Open",
            2 => "WEP",
            3 => "WPA-Enterprise",
            4 => "WPA-Personal",
            6 => "WPA2-Enterprise",
            7 => "WPA2-Personal",
            8 | 11 => "WPA3-Enterprise",
            9 => "WPA3-Personal",
            10 => "OWE",
            _ => return None,
        })
    }

    fn location_denied() -> anyhow::Error {
        anyhow!(crate::ts(
            "Windows blocks Wi-Fi scanning while Location is off. Turn on Settings › Privacy & security › Location, including \"Let desktop apps access your location\", then scan again.",
            "Konum kapalıyken Windows Wi-Fi taramasını engelliyor. Ayarlar › Gizlilik ve güvenlik › Konum'u ve \"Masaüstü uygulamalarının konumunuza erişmesine izin ver\" seçeneğini açıp tekrar tarayın."
        ))
    }

    fn radio_off() -> anyhow::Error {
        anyhow!(crate::ts(
            "Wi-Fi is turned off. Turn it on (quick settings, the Wi-Fi key, or disable Airplane mode), then scan again.",
            "Wi-Fi kapalı. Hızlı ayarlardan, Wi-Fi tuşundan veya Uçak modunu kapatarak açın, sonra tekrar tarayın."
        ))
    }

    fn api_error(what: &str, code: u32) -> anyhow::Error {
        match code {
            ERROR_ACCESS_DENIED => location_denied(),
            ERROR_NOT_READY | ERROR_NDIS_DOT11_POWER_STATE_INVALID => radio_off(),
            _ => anyhow!(t!(
                "Wi-Fi scan failed ({what}, Windows error {code}).",
                "Wi-Fi taraması başarısız oldu ({what}, Windows hata kodu {code})."
            )),
        }
    }

    /// True when every radio of the interface is switched off (software or
    /// hardware). Unknown state counts as on.
    fn radio_is_off(client: &Client, guid: &Guid) -> bool {
        let mut size = 0u32;
        let mut data = WlanBuf::<RadioState>::null();
        // SAFETY: valid handle/GUID; out-pointers are valid locals. The
        // returned buffer is owned by `data` and freed on drop.
        let rc = unsafe {
            WlanQueryInterface(
                client.0,
                guid,
                WLAN_INTF_OPCODE_RADIO_STATE,
                ptr::null_mut(),
                &mut size,
                ptr::addr_of_mut!(data.0).cast(),
                ptr::null_mut(),
            )
        };
        if rc != ERROR_SUCCESS || data.0.is_null() || (size as usize) < std::mem::size_of::<u32>() {
            return false;
        }
        // SAFETY: the API returned a WLAN_RADIO_STATE; `count` is clamped
        // to the fixed array length.
        let state = unsafe { &*data.0 };
        let phys = &state.phys[..(state.count as usize).min(state.phys.len())];
        !phys.is_empty()
            && phys.iter().all(|p| p.software == DOT11_RADIO_STATE_OFF || p.hardware == DOT11_RADIO_STATE_OFF)
    }

    /// BSSID of the current connection, if connected.
    fn connected_bssid(client: &Client, guid: &Guid) -> Option<[u8; 6]> {
        let mut size = 0u32;
        let mut data = WlanBuf::<ConnectionAttributes>::null();
        // SAFETY: as in `radio_is_off`.
        let rc = unsafe {
            WlanQueryInterface(
                client.0,
                guid,
                WLAN_INTF_OPCODE_CURRENT_CONNECTION,
                ptr::null_mut(),
                &mut size,
                ptr::addr_of_mut!(data.0).cast(),
                ptr::null_mut(),
            )
        };
        if rc != ERROR_SUCCESS || data.0.is_null() || (size as usize) < std::mem::size_of::<ConnectionAttributes>() {
            return None;
        }
        // SAFETY: the API returned a full WLAN_CONNECTION_ATTRIBUTES.
        let attrs = unsafe { &*data.0 };
        (attrs.state == WLAN_INTERFACE_STATE_CONNECTED).then_some(attrs.association.bssid)
    }

    /// Security name per SSID from the available-network list (best effort).
    fn security_by_ssid(client: &Client, guid: &Guid) -> HashMap<Vec<u8>, &'static str> {
        let mut map = HashMap::new();
        let mut list = WlanBuf::<AvailableNetworkList>::null();
        // SAFETY: valid handle/GUID; the returned buffer is owned by `list`.
        let rc = unsafe { WlanGetAvailableNetworkList(client.0, guid, 0, ptr::null_mut(), &mut list.0) };
        if rc != ERROR_SUCCESS || list.0.is_null() {
            return map;
        }
        // SAFETY: the API returned a list whose `count` elements follow the
        // header; it lives until `list` is dropped at the end of this fn.
        let nets = unsafe { items(ptr::addr_of!((*list.0).items).cast::<AvailableNetwork>(), (*list.0).count) };
        for n in nets {
            if let Some(name) = security_name(n.auth_algorithm, n.cipher_algorithm) {
                let len = (n.ssid.len as usize).min(32);
                map.entry(n.ssid.ssid[..len].to_vec()).or_insert(name);
            }
        }
        map
    }

    pub fn scan() -> Result<Option<WifiScan>> {
        let mut negotiated = 0u32;
        let mut handle: Handle = ptr::null_mut();
        // SAFETY: out-pointers are valid locals.
        let rc = unsafe { WlanOpenHandle(2, ptr::null_mut(), &mut negotiated, &mut handle) };
        match rc {
            ERROR_SUCCESS => {}
            ERROR_SERVICE_NOT_ACTIVE | ERROR_SERVICE_DOES_NOT_EXIST | ERROR_SERVICE_DISABLED | ERROR_NOT_SUPPORTED => {
                return Ok(None)
            }
            code => return Err(api_error("WlanOpenHandle", code)),
        }
        let client = Client(handle);

        let mut ifaces = WlanBuf::<InterfaceInfoList>::null();
        // SAFETY: valid handle; the returned buffer is owned by `ifaces`.
        let rc = unsafe { WlanEnumInterfaces(client.0, ptr::null_mut(), &mut ifaces.0) };
        if rc != ERROR_SUCCESS {
            return Err(api_error("WlanEnumInterfaces", rc));
        }
        if ifaces.0.is_null() {
            return Ok(None);
        }
        // SAFETY: the API returned a list whose `count` elements follow the
        // header; it lives as long as `ifaces`.
        let list = unsafe { items(ptr::addr_of!((*ifaces.0).items).cast::<InterfaceInfo>(), (*ifaces.0).count) };
        let Some(iface) = list.iter().find(|i| i.state == WLAN_INTERFACE_STATE_CONNECTED).or(list.first()) else {
            return Ok(None);
        };
        let guid = iface.guid;
        let description = utf16(&iface.description);

        if iface.state == WLAN_INTERFACE_STATE_NOT_READY || radio_is_off(&client, &guid) {
            return Err(radio_off());
        }

        // SAFETY: valid handle/GUID; no SSID or IE data.
        let rc = unsafe { WlanScan(client.0, &guid, ptr::null(), ptr::null(), ptr::null_mut()) };
        match rc {
            ERROR_SUCCESS => std::thread::sleep(std::time::Duration::from_millis(3500)),
            ERROR_ACCESS_DENIED => return Err(location_denied()),
            // A scan may already be running or be refused while connecting;
            // the cached BSS list is still useful.
            _ => {}
        }

        let mut bss = WlanBuf::<BssList>::null();
        // SAFETY: valid handle/GUID; the returned buffer is owned by `bss`.
        let rc = unsafe {
            WlanGetNetworkBssList(client.0, &guid, ptr::null(), DOT11_BSS_TYPE_ANY, 0, ptr::null_mut(), &mut bss.0)
        };
        if rc != ERROR_SUCCESS {
            return Err(api_error("WlanGetNetworkBssList", rc));
        }

        let current = connected_bssid(&client, &guid);
        let security = security_by_ssid(&client, &guid);

        let mut networks = Vec::new();
        if !bss.0.is_null() {
            // SAFETY: as for the interface list; lives as long as `bss`.
            let entries = unsafe { items(ptr::addr_of!((*bss.0).items).cast::<BssEntry>(), (*bss.0).count) };
            for e in entries {
                let mhz = e.ch_center_frequency_khz / 1000;
                let (Some(band), Some(channel)) = (band_from_freq_mhz(mhz), channel_from_freq_mhz(mhz)) else {
                    continue;
                };
                let len = (e.ssid.len as usize).min(32);
                networks.push(WifiNetwork {
                    ssid: ssid_string(&e.ssid),
                    bssid: Some(mac(&e.bssid)),
                    channel,
                    band,
                    signal_dbm: e.rssi,
                    security: security.get(&e.ssid.ssid[..len]).map(|s| s.to_string()),
                    connected: current == Some(e.bssid),
                });
            }
        }

        Ok(Some(WifiScan { interface: Some(description), networks }))
    }
}

// --------------------------------------------------------------- open URL

/// Opens `url` through Explorer, which passes it to the already running,
/// non-elevated shell, so the browser does not inherit administrator rights.
pub fn open_url(url: &str) -> Result<()> {
    crate::cmd::command("explorer.exe")
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| anyhow::anyhow!(t!("Could not open the browser: {e}", "Tarayıcı açılamadı: {e}")))
}

// ----------------------------------------------------------- backup/restore

/// HKLM key holding the WinHTTP proxy (`WinHttpSettings`, REG_BINARY), which
/// is what `netsh winhttp set/reset proxy` writes.
const WINHTTP_KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Internet Settings\Connections";
const WINHTTP_VALUE: &str = "WinHttpSettings";

/// `extra` keys used in the Windows backup.
const X_GUID: &str = "guid";
const X_IF_INDEX: &str = "if_index";
const X_DHCP_SERVERS: &str = "dhcp_servers";
const X_WINHTTP_HEX: &str = "winhttp_settings_hex";
const X_AUTO_CONFIG_URL: &str = "auto_config_url";

/// One PowerShell call that prints the settings as compact JSON. Static DNS
/// is the per-interface registry value `NameServer` (non-empty = static);
/// `DhcpNameServer` holds what DHCP handed out. Locale independent.
/// The script contains no double quotes (they don't survive the Windows
/// command-line round trip into powershell.exe reliably).
const READ_SCRIPT: &str = r#"$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
function Get-Val($k, $n) { if ($k -and ($k.PSObject.Properties.Name -contains $n)) { $k.$n } else { $null } }
function Get-Str($k, $n) { $v = Get-Val $k $n; if ($null -eq $v) { $null } else { [string]$v } }
$dns = New-Object System.Collections.Generic.List[object]
foreach ($a in @(Get-NetAdapter | Where-Object Status -eq 'Up')) {
  $g = [string]$a.InterfaceGuid
  $k = Get-ItemProperty -LiteralPath ('HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\' + $g) -ErrorAction SilentlyContinue
  $k6 = Get-ItemProperty -LiteralPath ('HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip6\Parameters\Interfaces\' + $g) -ErrorAction SilentlyContinue
  $dns.Add([ordered]@{ name = [string]$a.Name; guid = $g; index = [long]$a.ifIndex; name_server = (Get-Str $k 'NameServer'); dhcp_name_server = (Get-Str $k 'DhcpNameServer'); name_server6 = [string](Get-Str $k6 'NameServer') })
}
$i = Get-ItemProperty -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings' -ErrorAction SilentlyContinue
$c = Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Internet Settings\Connections' -ErrorAction SilentlyContinue
$w = Get-Val $c 'WinHttpSettings'
$hex = $null
if ($null -ne $w) { $hex = -join (@($w) | ForEach-Object { ([byte]$_).ToString('x2') }) }
$pe = Get-Val $i 'ProxyEnable'
$pen = $null
if ($null -ne $pe) { $pen = [long]$pe }
[ordered]@{ dns = $dns.ToArray(); proxy_enable = $pen; proxy_server = (Get-Str $i 'ProxyServer'); proxy_override = (Get-Str $i 'ProxyOverride'); auto_config_url = (Get-Str $i 'AutoConfigURL'); winhttp_hex = $hex } | ConvertTo-Json -Depth 5 -Compress"#;

/// Lists every adapter (any status) as `{GUID}<TAB>Name`.
const ADAPTERS_SCRIPT: &str = r#"[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
Get-NetAdapter | ForEach-Object { [string]$_.InterfaceGuid + [char]9 + [string]$_.Name }"#;

#[derive(Debug, serde::Deserialize)]
#[serde(untagged)]
enum OneOrMany<T> {
    Many(Vec<T>),
    One(T),
}

impl<T> OneOrMany<T> {
    fn into_vec(self) -> Vec<T> {
        match self {
            OneOrMany::Many(v) => v,
            OneOrMany::One(x) => vec![x],
        }
    }
}

#[derive(Debug, serde::Deserialize)]
struct RawSettings {
    #[serde(default)]
    dns: Option<OneOrMany<RawDns>>,
    proxy_enable: Option<i64>,
    proxy_server: Option<String>,
    proxy_override: Option<String>,
    auto_config_url: Option<String>,
    winhttp_hex: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
struct RawDns {
    name: String,
    guid: Option<String>,
    index: Option<i64>,
    name_server: Option<String>,
    dhcp_name_server: Option<String>,
    /// Static IPv6 servers; empty = automatic.
    #[serde(default)]
    name_server6: Option<String>,
}

/// Splits a registry `NameServer` / `DhcpNameServer` value ("1.1.1.1,8.8.8.8",
/// or space separated on older systems) into addresses, in order.
fn parse_name_servers(s: &str) -> Vec<String> {
    s.split([',', ' ', ';', '\t'])
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(String::from)
        .collect()
}

/// True for an even-length, non-empty string of hex digits.
fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.len().is_multiple_of(2) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Turns the JSON printed by [`READ_SCRIPT`] into backup records.
fn parse_settings_json(json: &str) -> Result<(Vec<crate::backup::DnsBackup>, crate::backup::ProxyBackup)> {
    use std::collections::BTreeMap;
    let raw: RawSettings = serde_json::from_str(json.trim().trim_start_matches('\u{feff}'))?;

    let dns = raw
        .dns
        .map(OneOrMany::into_vec)
        .unwrap_or_default()
        .into_iter()
        .filter(|d| !d.name.trim().is_empty())
        .map(|d| {
            let statics = parse_name_servers(d.name_server.as_deref().unwrap_or(""));
            let mut extra = BTreeMap::new();
            if let Some(g) = d.guid.filter(|g| !g.trim().is_empty()) {
                extra.insert(X_GUID.to_string(), g.trim().to_string());
            }
            if let Some(i) = d.index {
                extra.insert(X_IF_INDEX.to_string(), i.to_string());
            }
            let dhcp = parse_name_servers(d.dhcp_name_server.as_deref().unwrap_or(""));
            if !dhcp.is_empty() {
                extra.insert(X_DHCP_SERVERS.to_string(), dhcp.join(","));
            }
            if let Some(v6) = d.name_server6 {
                extra.insert(crate::backup::X_IPV6.to_string(), parse_name_servers(&v6).join(","));
            }
            crate::backup::DnsBackup {
                interface: d.name.trim().to_string(),
                servers: (!statics.is_empty()).then_some(statics),
                extra,
            }
        })
        .collect();

    let mut extra = BTreeMap::new();
    if let Some(h) = raw.winhttp_hex.map(|h| h.trim().to_ascii_lowercase()).filter(|h| is_hex(h)) {
        extra.insert(X_WINHTTP_HEX.to_string(), h);
    }
    if let Some(u) = raw.auto_config_url {
        extra.insert(X_AUTO_CONFIG_URL.to_string(), u);
    }
    let proxy = crate::backup::ProxyBackup {
        enabled: raw.proxy_enable.unwrap_or(0) != 0,
        server: raw.proxy_server,
        bypass: raw.proxy_override,
        extra,
    };
    Ok((dns, proxy))
}

/// Static IPv6 DNS servers in a backup (empty = automatic); `None` when the
/// backup is from a version that didn't save them.
fn dns6_of(d: &crate::backup::DnsBackup) -> Option<Vec<String>> {
    d.extra.get(crate::backup::X_IPV6).map(|s| parse_name_servers(s))
}

/// Parses `{GUID}<TAB>Name` lines from [`ADAPTERS_SCRIPT`].
fn parse_adapters(out: &str) -> Vec<(String, String)> {
    out.lines()
        .filter_map(|l| {
            let (guid, name) = l.trim_start_matches('\u{feff}').split_once('\t')?;
            let name = name.trim();
            (!name.is_empty()).then(|| (guid.trim().to_string(), name.to_string()))
        })
        .collect()
}

/// Current name of a backed-up interface: matched by GUID first (survives a
/// rename), then by name (case-insensitive). `None` = adapter is gone.
fn resolve_interface(d: &crate::backup::DnsBackup, adapters: &[(String, String)]) -> Option<String> {
    if let Some(g) = d.extra.get(X_GUID) {
        if let Some((_, name)) = adapters.iter().find(|(ag, _)| ag.eq_ignore_ascii_case(g)) {
            return Some(name.clone());
        }
    }
    adapters
        .iter()
        .find(|(_, n)| n.eq_ignore_ascii_case(&d.interface))
        .map(|(_, n)| n.clone())
}

/// Reads the current DNS (per active interface, IPv4) and proxy settings.
pub fn read_network_settings() -> Result<(Vec<crate::backup::DnsBackup>, crate::backup::ProxyBackup)> {
    let out = run("powershell", &["-NoProfile", "-NonInteractive", "-Command", READ_SCRIPT])?;
    parse_settings_json(&out).map_err(|e| {
        anyhow::anyhow!(t!(
            "Could not read the current network settings: {e:#}",
            "Mevcut ağ ayarları okunamadı: {e:#}"
        ))
    })
}

/// Restores DNS for one interface; returns the netsh output.
/// Writes a WinINet string value, or deletes it when `None`.
fn reg_set_or_delete(value: &str, data: Option<&str>) -> Result<()> {
    match data {
        Some(d) => reg_set(value, "REG_SZ", d),
        None => {
            // Deleting a value that does not exist fails: that is fine.
            if run("reg", &["query", INET_KEY, "/v", value]).is_ok() {
                run("reg", &["delete", INET_KEY, "/v", value, "/f"])?;
            }
            Ok(())
        }
    }
}

/// Applies a backup taken by `read_network_settings`; returns a log.
/// Every step is attempted; if any fails, the error carries the full log.
pub fn restore_network(b: &crate::backup::NetworkBackup) -> Result<String> {
    let mut log = String::new();
    let mut failures: Vec<String> = Vec::new();

    // ---- DNS
    let adapters = run("powershell", &["-NoProfile", "-NonInteractive", "-Command", ADAPTERS_SCRIPT])
        .map(|o| parse_adapters(&o))
        .unwrap_or_default();
    let (now, _) = read_network_settings().unwrap_or_default();
    for d in &b.dns {
        let name = if adapters.is_empty() {
            // Could not list adapters: try the saved name; netsh reports if it's gone.
            Some(d.interface.clone())
        } else {
            resolve_interface(d, &adapters)
        };
        let Some(name) = name else {
            log.push_str(&t!(
                "→ '{}': adapter no longer exists, skipped\n",
                "→ '{}': bağdaştırıcı artık yok, atlandı\n",
                d.interface
            ));
            continue;
        };
        let servers = d.servers.as_deref().filter(|s| !s.is_empty());
        match servers {
            Some(s) => log.push_str(&t!(
                "→ '{name}': restoring DNS {}\n",
                "→ '{name}': DNS geri yükleniyor: {}\n",
                s.join(", ")
            )),
            None => log.push_str(&t!(
                "→ '{name}': restoring automatic DNS (DHCP)\n",
                "→ '{name}': otomatik DNS (DHCP) geri yükleniyor\n"
            )),
        }
        // IPv6 only where it differs: adapters without IPv6 reject the command.
        let v6 = dns6_of(d).filter(|v6| now.iter().any(|n| n.interface == name && dns6_of(n).is_some_and(|cur| cur != *v6)));
        let restored = set_dns_one("ipv4", &name, servers).and_then(|mut out| {
            if let Some(v6) = &v6 {
                out.push_str(&set_dns_one("ipv6", &name, (!v6.is_empty()).then_some(v6.as_slice()))?);
            }
            Ok(out)
        });
        match restored {
            Ok(out) => log.push_str(&out),
            Err(e) => {
                log.push_str(&format!("  ✗ {e:#}\n"));
                failures.push(t!("DNS of '{name}'", "'{name}' DNS ayarı"));
            }
        }
    }

    // ---- WinINet (user proxy)
    let p = &b.proxy;
    log.push_str(ts(
        "→ Restoring the user proxy (WinINet)...\n",
        "→ Kullanıcı proxy'si geri yükleniyor (WinINet)...\n",
    ));
    let steps: [(&str, Result<()>); 4] = [
        ("ProxyEnable", reg_set("ProxyEnable", "REG_DWORD", if p.enabled { "1" } else { "0" })),
        ("ProxyServer", reg_set_or_delete("ProxyServer", p.server.as_deref())),
        ("ProxyOverride", reg_set_or_delete("ProxyOverride", p.bypass.as_deref())),
        ("AutoConfigURL", reg_set_or_delete("AutoConfigURL", p.extra.get(X_AUTO_CONFIG_URL).map(String::as_str))),
    ];
    for (v, r) in steps {
        if let Err(e) = r {
            log.push_str(&format!("  ✗ {v}: {e:#}\n"));
            failures.push(v.to_string());
        }
    }
    announce_proxy_change();
    let show = |v: Option<&String>| v.cloned().unwrap_or_else(|| "-".to_string());
    log.push_str(&format!(
        "  ProxyEnable={}, ProxyServer={}, ProxyOverride={}, AutoConfigURL={}\n",
        u8::from(p.enabled),
        show(p.server.as_ref()),
        show(p.bypass.as_ref()),
        show(p.extra.get(X_AUTO_CONFIG_URL)),
    ));

    // ---- WinHTTP
    log.push_str(ts("→ Restoring the WinHTTP proxy...\n", "→ WinHTTP proxy'si geri yükleniyor...\n"));
    let winhttp = match p.extra.get(X_WINHTTP_HEX).filter(|h| is_hex(h)) {
        Some(hex) => run("reg", &["add", WINHTTP_KEY, "/v", WINHTTP_VALUE, "/t", "REG_BINARY", "/d", hex, "/f"]),
        None => run("netsh", &["winhttp", "reset", "proxy"]),
    };
    match winhttp {
        Ok(out) => push_nonempty(&mut log, &out),
        Err(e) => {
            log.push_str(&format!("  ✗ {e:#}\n"));
            failures.push("WinHTTP".to_string());
        }
    }

    // ---- flush
    match flush_dns() {
        Ok(out) => {
            log.push_str(&out);
            log.push('\n');
        }
        Err(e) => {
            log.push_str(&format!("  ✗ {e:#}\n"));
            failures.push("ipconfig /flushdns".to_string());
        }
    }
    log.push_str(ts(
        "ℹ️  Open apps pick up the proxy change when restarted.",
        "ℹ️  Açık uygulamalar proxy değişikliğini yeniden başlatıldıklarında alır.",
    ));

    if failures.is_empty() {
        Ok(log)
    } else {
        bail!(
            "{}\n{log}",
            t!(
                "Some settings could not be restored: {}",
                "Bazı ayarlar geri yüklenemedi: {}",
                failures.join(", ")
            )
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Realistic output of READ_SCRIPT (Wi-Fi on DHCP, Ethernet static, a
    // VPN adapter without a Tcpip key, WinINet proxy on with a PAC file).
    const SAMPLE: &str = r#"{"dns":[{"name":"Wi-Fi","guid":"{5D1E3B2A-1C4F-4F0B-9E2D-0A1B2C3D4E5F}","index":17,"name_server":"","dhcp_name_server":"192.168.1.1 fd00::1"},{"name":"Ethernet 2","guid":"{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}","index":9,"name_server":"1.1.1.1,1.0.0.1","dhcp_name_server":null},{"name":"Kablosuz Ağ Bağlantısı","guid":"{11111111-2222-3333-4444-555555555555}","index":23,"name_server":null,"dhcp_name_server":null}],"proxy_enable":1,"proxy_server":"proxy.corp:8080","proxy_override":"*.corp;<local>","auto_config_url":"http://wpad/proxy.pac","winhttp_hex":"2800000000000000010000000000000000000000"}"#;

    #[test]
    fn script_has_no_double_quotes() {
        assert!(!READ_SCRIPT.contains('"'));
        assert!(!ADAPTERS_SCRIPT.contains('"'));
    }

    #[test]
    fn name_servers() {
        assert_eq!(parse_name_servers("1.1.1.1,8.8.8.8"), vec!["1.1.1.1", "8.8.8.8"]);
        assert_eq!(parse_name_servers(" 10.0.0.1 10.0.0.2 "), vec!["10.0.0.1", "10.0.0.2"]);
        assert!(parse_name_servers("").is_empty());
    }

    #[test]
    fn hex_check() {
        assert!(is_hex("2800000000000000"));
        assert!(is_hex("0aFF"));
        assert!(!is_hex(""));
        assert!(!is_hex("abc"));
        assert!(!is_hex("zz"));
    }

    #[test]
    fn parses_settings() {
        let (dns, proxy) = parse_settings_json(SAMPLE).unwrap();
        assert_eq!(dns.len(), 3);
        assert_eq!(dns[0].interface, "Wi-Fi");
        assert_eq!(dns[0].servers, None);
        assert_eq!(dns[0].extra.get(X_DHCP_SERVERS).unwrap(), "192.168.1.1,fd00::1");
        assert_eq!(dns[0].extra.get(X_IF_INDEX).unwrap(), "17");
        assert_eq!(dns[1].servers, Some(vec!["1.1.1.1".to_string(), "1.0.0.1".to_string()]));
        assert_eq!(dns[1].extra.get(X_GUID).unwrap(), "{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}");
        assert_eq!(dns[2].interface, "Kablosuz Ağ Bağlantısı");
        assert_eq!(dns[2].servers, None);
        assert!(proxy.enabled);
        assert_eq!(proxy.server.as_deref(), Some("proxy.corp:8080"));
        assert_eq!(proxy.bypass.as_deref(), Some("*.corp;<local>"));
        assert_eq!(proxy.extra.get(X_AUTO_CONFIG_URL).unwrap(), "http://wpad/proxy.pac");
        assert_eq!(proxy.extra.get(X_WINHTTP_HEX).unwrap(), "2800000000000000010000000000000000000000");
    }

    #[test]
    fn parses_minimal_and_single_object() {
        // No proxy values at all, a single adapter serialized as an object
        // (older PowerShell), and a leading BOM.
        let json = "\u{feff}{\"dns\":{\"name\":\"Ethernet\",\"guid\":\"{X}\",\"index\":4,\"name_server\":\"\",\"dhcp_name_server\":\"10.0.0.1\"},\"proxy_enable\":null,\"proxy_server\":null,\"proxy_override\":null,\"auto_config_url\":null,\"winhttp_hex\":null}";
        let (dns, proxy) = parse_settings_json(json).unwrap();
        assert_eq!(dns.len(), 1);
        assert_eq!(dns[0].servers, None);
        assert_eq!(proxy, crate::backup::ProxyBackup::default());

        let (dns, _) = parse_settings_json(r#"{"dns":[],"proxy_enable":0}"#).unwrap();
        assert!(dns.is_empty());
    }

    #[test]
    fn adapters_and_resolution() {
        let out = "{5D1E3B2A-1C4F-4F0B-9E2D-0A1B2C3D4E5F}\tWLAN\n{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}\tEthernet 2\n\n";
        let adapters = parse_adapters(out);
        assert_eq!(adapters.len(), 2);
        let (dns, _) = parse_settings_json(SAMPLE).unwrap();
        // Renamed Wi-Fi -> WLAN: found by GUID.
        assert_eq!(resolve_interface(&dns[0], &adapters).as_deref(), Some("WLAN"));
        assert_eq!(resolve_interface(&dns[1], &adapters).as_deref(), Some("Ethernet 2"));
        // Gone.
        assert_eq!(resolve_interface(&dns[2], &adapters), None);
        // No GUID saved: by name, case-insensitive.
        let d = crate::backup::DnsBackup {
            interface: "ethernet 2".into(),
            servers: None,
            extra: Default::default(),
        };
        assert_eq!(resolve_interface(&d, &adapters).as_deref(), Some("Ethernet 2"));
    }
}

/// One PowerShell call that prints every adapter as compact JSON (no double
/// quotes; see [`READ_SCRIPT`]). Read-only.
const ADAPTER_INFO_SCRIPT: &str = r#"$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$ips = @(Get-NetIPAddress)
$routes = @(Get-NetRoute -DestinationPrefix '0.0.0.0/0','::/0' | Where-Object { $_.NextHop -ne '0.0.0.0' -and $_.NextHop -ne '::' })
$dns = @(Get-DnsClientServerAddress -AddressFamily IPv4)
$ifs = @(Get-NetIPInterface -AddressFamily IPv4)
$cfg = @(Get-CimInstance Win32_NetworkAdapterConfiguration)
$out = New-Object System.Collections.Generic.List[object]
foreach ($a in @(Get-NetAdapter)) {
  $i = [long]$a.ifIndex
  $v4 = @($ips | Where-Object { $_.InterfaceIndex -eq $i -and $_.AddressFamily -eq 2 } | ForEach-Object { [string]$_.IPAddress + '/' + [string]$_.PrefixLength })
  $v6 = @($ips | Where-Object { $_.InterfaceIndex -eq $i -and $_.AddressFamily -eq 23 } | ForEach-Object { ([string]$_.IPAddress).Split('%')[0] + '/' + [string]$_.PrefixLength })
  $gw = @($routes | Where-Object InterfaceIndex -eq $i | Sort-Object AddressFamily | ForEach-Object { [string]$_.NextHop } | Select-Object -Unique)
  $d = @($dns | Where-Object InterfaceIndex -eq $i | ForEach-Object { $_.ServerAddresses } | ForEach-Object { [string]$_ })
  $f = $ifs | Where-Object InterfaceIndex -eq $i | Select-Object -First 1
  $c = $cfg | Where-Object InterfaceIndex -eq $i | Select-Object -First 1
  $dhcp = $null
  if ($f) { $dhcp = ([string]$f.Dhcp -eq 'Enabled') }
  $lease = $null
  if ($c -and $c.DHCPEnabled -and $c.DHCPLeaseExpires) { $lease = $c.DHCPLeaseExpires.ToString('yyyy-MM-dd HH:mm') }
  $out.Add([ordered]@{ name = [string]$a.Name; desc = [string]$a.InterfaceDescription; status = [string]$a.Status; virtual = [bool]$a.Virtual; medium = [string]$a.PhysicalMediaType; speed = [long]$a.Speed; mac = [string]$a.MacAddress; mtu = [long]$a.MtuSize; ipv4 = $v4; ipv6 = $v6; gateways = $gw; dhcp = $dhcp; lease = $lease; dns = $d })
}
ConvertTo-Json -InputObject $out.ToArray() -Depth 4 -Compress"#;

#[derive(Debug, serde::Deserialize)]
struct RawAdapter {
    name: String,
    #[serde(default)]
    desc: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    r#virtual: Option<bool>,
    #[serde(default)]
    medium: Option<String>,
    #[serde(default)]
    speed: Option<i64>,
    #[serde(default)]
    mac: Option<String>,
    #[serde(default)]
    mtu: Option<i64>,
    #[serde(default)]
    ipv4: Option<OneOrMany<String>>,
    #[serde(default)]
    ipv6: Option<OneOrMany<String>>,
    #[serde(default)]
    gateways: Option<OneOrMany<String>>,
    #[serde(default)]
    dhcp: Option<bool>,
    #[serde(default)]
    lease: Option<String>,
    #[serde(default)]
    dns: Option<OneOrMany<String>>,
}

/// Turns the JSON printed by [`ADAPTER_INFO_SCRIPT`] into adapters (sorted).
fn parse_adapter_info_json(json: &str) -> Result<Vec<crate::adapters::Adapter>> {
    use crate::adapters::{self as ad, Kind};
    let json = json.trim().trim_start_matches('\u{feff}');
    if json.is_empty() {
        return Ok(Vec::new());
    }
    let raw: OneOrMany<RawAdapter> = serde_json::from_str(json)?;
    let list_of = |v: Option<OneOrMany<String>>| -> Vec<String> {
        v.map(OneOrMany::into_vec).unwrap_or_default().into_iter().filter(|s| !s.trim().is_empty()).collect()
    };
    let mut list: Vec<ad::Adapter> = raw
        .into_vec()
        .into_iter()
        .filter(|r| !r.name.trim().is_empty())
        .map(|r| {
            let medium = r.medium.unwrap_or_default().to_ascii_lowercase();
            let ipv4 = list_of(r.ipv4)
                .into_iter()
                .filter(|ip| !ip.starts_with("169.254."))
                .collect::<Vec<_>>();
            ad::Adapter {
                name: r.name.trim().to_string(),
                description: r.desc.unwrap_or_default().trim().to_string(),
                kind: if medium.contains("802.11") {
                    Kind::Wifi
                } else if medium.contains("802.3") {
                    Kind::Ethernet
                } else {
                    Kind::Other
                },
                up: r.status.as_deref() == Some("Up"),
                is_virtual: r.r#virtual.unwrap_or(false),
                speed_bps: r.speed.filter(|s| *s > 0).map(|s| s as u64),
                mac: r.mac.as_deref().and_then(ad::normalize_mac),
                mtu: r.mtu.filter(|m| *m > 0 && *m < u32::MAX as i64).map(|m| m as u32),
                dhcp: if ipv4.is_empty() { None } else { r.dhcp },
                ipv4,
                ipv6: list_of(r.ipv6),
                gateways: list_of(r.gateways),
                lease_ends: r.lease.filter(|l| !l.trim().is_empty()),
                dns: list_of(r.dns),
            }
        })
        .collect();
    ad::sort(&mut list);
    Ok(list)
}

/// Every network adapter with its addresses and settings (read-only).
pub fn adapters() -> Result<Vec<crate::adapters::Adapter>> {
    let out = run("powershell", &["-NoProfile", "-NonInteractive", "-Command", ADAPTER_INFO_SCRIPT])?;
    parse_adapter_info_json(&out).map_err(|e| {
        anyhow::anyhow!(t!("Could not read the network adapters: {e:#}", "Ağ bağdaştırıcıları okunamadı: {e:#}"))
    })
}

#[cfg(test)]
mod repair_tests {
    use super::*;
    use crate::adapters::Adapter;

    fn adapter(name: &str, gateway: &str, dhcp: Option<bool>) -> Adapter {
        let on = !gateway.is_empty();
        Adapter {
            name: name.into(),
            up: true,
            gateways: if on { vec![gateway.into()] } else { Vec::new() },
            ipv4: if on { vec!["192.168.1.20/24".into()] } else { Vec::new() },
            dhcp,
            ..Default::default()
        }
    }

    #[test]
    fn renews_only_the_adapter_in_use() {
        let host_only = Adapter { is_virtual: true, ..adapter("Ethernet 2", "", Some(true)) };
        let used = adapter("Ethernet", "192.168.1.1", Some(true));
        assert_eq!(lease_targets(&[host_only.clone(), used.clone()]), ["Ethernet"]);
        // No address from the router (169.254 addresses are dropped when read).
        let stuck = adapter("Wi-Fi", "", None);
        assert_eq!(lease_targets(&[host_only.clone(), stuck.clone()]), ["Wi-Fi"]);
        // A fixed address: nothing to renew, and the others are left alone.
        assert!(lease_targets(&[adapter("Ethernet", "192.168.1.1", Some(false)), stuck.clone()]).is_empty());
        assert!(!has_address(&[host_only, stuck], &["Wi-Fi".into()]));
        assert!(has_address(&[used], &["Ethernet".into()]));
    }

    #[test]
    fn ipv6_dns_changes_only_where_ipv6_reaches_the_internet() {
        let mut a = adapter("Ethernet", "192.168.1.1", Some(true));
        a.ipv6 = vec!["fe80::1/64".into()];
        assert!(!uses_ipv6(&a));
        a.ipv6.push("2001:db8::20/64".into());
        assert!(!uses_ipv6(&a), "an address without a gateway isn't a way out");
        a.gateways.push("fe80::ff".into());
        assert!(uses_ipv6(&a));
    }

    #[test]
    fn reads_static_ipv6_dns() {
        let read = |v6: &str| {
            let json = format!(r#"{{"dns":[{{"name":"Ethernet","guid":"{{X}}","index":4,"name_server":"","dhcp_name_server":""{v6}}}]}}"#);
            dns6_of(&parse_settings_json(&json).unwrap().0[0])
        };
        assert_eq!(read(r#","name_server6":"2001:db8::53,2001:db8::54""#).unwrap(), ["2001:db8::53", "2001:db8::54"]);
        assert_eq!(read(r#","name_server6":"""#), Some(Vec::new()), "automatic");
        assert_eq!(read(""), None);
    }

    /// Reads the real settings: cargo test --lib live_settings -- --ignored
    #[test]
    #[ignore]
    fn live_settings_include_ipv6_dns() {
        let (dns, _) = read_network_settings().unwrap();
        assert!(!dns.is_empty() && dns.iter().all(|d| dns6_of(d).is_some()));
    }
}

#[cfg(test)]
mod adapter_tests {
    use super::parse_adapter_info_json;
    use crate::adapters::Kind;

    #[test]
    fn parses_adapter_json() {
        let json = r#"[{"name":"Wi-Fi","desc":"Intel Wi-Fi","status":"Disconnected","virtual":false,"medium":"Native 802.11","speed":0,"mac":"3C-A9-F4-12-7E-0B","mtu":1500,"ipv4":"169.254.3.4/16","ipv6":[],"gateways":[],"dhcp":true,"lease":null,"dns":[]},
        {"name":"Ethernet","desc":"Realtek","status":"Up","virtual":false,"medium":"802.3","speed":1000000000,"mac":"D8-BB-C1-05-44-9E","mtu":1500,"ipv4":["192.168.1.31/24"],"ipv6":"fe80::1/64","gateways":["192.168.1.1"],"dhcp":true,"lease":"2026-12-10 21:10","dns":["8.8.8.8","8.8.4.4"]}]"#;
        let a = parse_adapter_info_json(json).unwrap();
        assert_eq!(a[0].name, "Ethernet");
        assert!(a[0].in_use());
        assert_eq!(a[0].kind, Kind::Ethernet);
        assert_eq!(a[0].ipv6, vec!["fe80::1/64"]);
        assert_eq!(a[0].mac.as_deref(), Some("D8:BB:C1:05:44:9E"));
        assert_eq!(a[1].kind, Kind::Wifi);
        assert!(a[1].ipv4.is_empty(), "APIPA addresses are dropped");
        assert_eq!(a[1].dhcp, None);
        assert_eq!(a[1].speed_bps, None);
        let one = parse_adapter_info_json(r#"{"name":"X","status":"Up"}"#).unwrap();
        assert_eq!(one.len(), 1);
    }
}

/// IPv4 neighbor (ARP) table entries of one adapter (read-only).
pub fn neighbors(adapter: &crate::adapters::Adapter) -> Result<Vec<crate::devices::Neighbor>> {
    const SCRIPT: &str = r#"[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
@(Get-NetNeighbor -AddressFamily IPv4 | ForEach-Object { [ordered]@{ alias = [string]$_.InterfaceAlias; ip = [string]$_.IPAddress; mac = [string]$_.LinkLayerAddress; state = [string]$_.State } }) | ConvertTo-Json -Compress"#;
    let out = run("powershell", &["-NoProfile", "-NonInteractive", "-Command", SCRIPT])?;
    Ok(crate::devices::parse_windows_json(&out, &adapter.name))
}

/// Wired (802.3) physical adapters with link state and counters (read-only).
pub fn ethernet_links() -> Result<Vec<crate::ethernet::Link>> {
    const SCRIPT: &str = r#"$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$out = New-Object System.Collections.Generic.List[object]
foreach ($a in @(Get-NetAdapter -Physical | Where-Object { [string]$_.PhysicalMediaType -eq '802.3' })) {
  $s = Get-NetAdapterStatistics -Name $a.Name
  $out.Add([ordered]@{ name = [string]$a.Name; desc = [string]$a.InterfaceDescription; up = ([string]$a.Status -eq 'Up'); speed = [long]$a.Speed; full = [bool]$a.FullDuplex; mtu = [long]$a.MtuSize;
    rxp = [long]($s.ReceivedUnicastPackets + $s.ReceivedMulticastPackets + $s.ReceivedBroadcastPackets); txp = [long]($s.SentUnicastPackets + $s.SentMulticastPackets + $s.SentBroadcastPackets);
    rxe = [long]$s.ReceivedPacketErrors; txe = [long]$s.OutboundPacketErrors; rxd = [long]$s.ReceivedDiscardedPackets; txd = [long]$s.OutboundDiscardedPackets })
}
ConvertTo-Json -InputObject $out.ToArray() -Compress"#;
    let out = run("powershell", &["-NoProfile", "-NonInteractive", "-Command", SCRIPT])?;
    Ok(crate::ethernet::parse_windows_json(&out))
}

/// Open TCP connections, listening TCP sockets and UDP ports with their apps (read-only).
pub fn connections() -> Result<Vec<crate::connections::Conn>> {
    const SCRIPT: &str = r#"$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$names = @{}
foreach ($p in @(Get-Process)) { $names[[int]$p.Id] = [string]$p.ProcessName }
$out = New-Object System.Collections.Generic.List[object]
foreach ($c in @(Get-NetTCPConnection)) {
  $s = [string]$c.State
  if ($s -eq 'TimeWait' -or $s -eq 'Bound' -or $s -eq 'Closed') { continue }
  $out.Add([ordered]@{ p = 't'; la = [string]$c.LocalAddress; lp = [int]$c.LocalPort; ra = [string]$c.RemoteAddress; rp = [int]$c.RemotePort; s = $s; pid = [int]$c.OwningProcess; app = $names[[int]$c.OwningProcess] })
}
foreach ($u in @(Get-NetUDPEndpoint)) {
  $out.Add([ordered]@{ p = 'u'; la = [string]$u.LocalAddress; lp = [int]$u.LocalPort; pid = [int]$u.OwningProcess; app = $names[[int]$u.OwningProcess] })
}
ConvertTo-Json -InputObject $out.ToArray() -Compress"#;
    let out = run("powershell", &["-NoProfile", "-NonInteractive", "-Command", SCRIPT])?;
    Ok(crate::connections::parse_windows_json(&out))
}

/// Firewall profiles and the enabled inbound rules of the profile in use (read-only).
pub fn firewall() -> Result<crate::firewall::Status> {
    const SCRIPT: &str = r#"$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$fw = New-Object -ComObject HNetCfg.FwPolicy2
$cur = [int]$fw.CurrentProfileTypes
$profiles = foreach ($t in 1,2,4) { [ordered]@{ t = $t; on = [bool]$fw.FirewallEnabled($t); inb = [int]$fw.DefaultInboundAction($t); outb = [int]$fw.DefaultOutboundAction($t) } }
$rules = foreach ($r in @($fw.Rules)) {
  if (-not $r.Enabled -or $r.Direction -ne 1 -or (($r.Profiles -band $cur) -eq 0)) { continue }
  [ordered]@{ n = [string]$r.Name; a = [string]$r.ApplicationName; p = [int]$r.Protocol; lp = [string]$r.LocalPorts; ra = [string]$r.RemoteAddresses; act = [int]$r.Action; g = [string]$r.Grouping }
}
$net = (@(Get-NetConnectionProfile) | Select-Object -First 1).Name
ConvertTo-Json -InputObject ([ordered]@{ cur = $cur; net = [string]$net; profiles = @($profiles); rules = @($rules) }) -Compress -Depth 4"#;
    let out = run("powershell", &["-NoProfile", "-NonInteractive", "-Command", SCRIPT])?;
    crate::firewall::parse_windows_json(&out).ok_or_else(|| anyhow::anyhow!("{}", crate::ts("Couldn't read the Windows Firewall settings.", "Windows Güvenlik Duvarı ayarları okunamadı.")))
}

/// A PowerShell single-quoted string literal.
fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Runs a firewall script that prints `{"ok":[ids]}` or `{"err":"..."}`.
fn firewall_script(body: &str) -> Result<Vec<String>> {
    Ok(match firewall_json(body)? {
        serde_json::Value::Array(a) => a.into_iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        serde_json::Value::String(s) => vec![s],
        _ => Vec::new(),
    })
}

/// Runs a firewall script that prints `{"ok":...}` or `{"err":"..."}`; returns `ok`.
fn firewall_json(body: &str) -> Result<serde_json::Value> {
    let script = format!(
        "$ErrorActionPreference = 'Stop'\n[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false\ntry {{\n{body}\n}} catch {{ ConvertTo-Json -InputObject ([ordered]@{{ err = [string]$_.Exception.Message }}) -Compress }}"
    );
    let out = run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script])?;
    #[derive(serde::Deserialize)]
    struct Reply {
        ok: Option<serde_json::Value>,
        err: Option<String>,
    }
    let r: Reply = serde_json::from_str(out.trim().trim_start_matches('\u{feff}')).map_err(|_| anyhow::anyhow!("{}", out.trim()))?;
    if let Some(e) = r.err {
        bail!("{e}");
    }
    Ok(r.ok.unwrap_or(serde_json::Value::Null))
}

/// The inbound port rules in the "Netalp" rule group.
pub fn firewall_port_rules() -> Result<Vec<crate::firewall::PortRule>> {
    let v = firewall_json(
        r#"$rows = @(foreach ($r in @(Get-NetFirewallRule -Group 'Netalp' -ErrorAction SilentlyContinue)) {
  $pf = $r | Get-NetFirewallPortFilter
  $af = $r | Get-NetFirewallAddressFilter
  [ordered]@{ id = [string]$r.Name; name = [string]$r.DisplayName; act = [string]$r.Action; proto = [string]$pf.Protocol; ports = (@($pf.LocalPort) -join ','); from = (@($af.RemoteAddress) -join ',') }
})
ConvertTo-Json -InputObject ([ordered]@{ ok = $rows }) -Compress -Depth 4"#,
    )?;
    Ok(crate::firewall::parse_windows_ports(&v.to_string()))
}

/// Adds the inbound rule(s) for `spec`: one per protocol, named `<id>-tcp`
/// / `<id>-udp`, in the "Netalp" group, for every network profile.
pub fn firewall_port_add(id: &str, spec: &crate::firewall::PortSpec) -> Result<()> {
    let ports = spec.ports.split(',').map(ps_quote).collect::<Vec<_>>().join(",");
    let id = if id.starts_with("Netalp-") { id.to_string() } else { format!("Netalp-{id}") };
    let mut body = String::new();
    for p in spec.proto.parts() {
        body.push_str(&format!(
            "New-NetFirewallRule -Name {} -DisplayName {} -Group 'Netalp' -Direction Inbound -Action {} -Protocol {} -LocalPort @({ports}) -RemoteAddress {} -Profile Any | Out-Null\n",
            ps_quote(&format!("{id}-{p}")),
            ps_quote(&format!("{}{}", crate::firewall::PORT_PREFIX, spec.name)),
            if spec.allow { "Allow" } else { "Block" },
            p.to_ascii_uppercase(),
            if spec.local_only { "LocalSubnet" } else { "Any" },
        ));
    }
    body.push_str("ConvertTo-Json -InputObject ([ordered]@{ ok = @() }) -Compress");
    firewall_json(&body).map(|_| ())
}

/// Deletes the rule(s) of one Netalp port rule.
pub fn firewall_port_remove(id: &str) -> Result<()> {
    let body = format!(
        r#"$ids = @(foreach ($r in @(Get-NetFirewallRule -Group 'Netalp' -ErrorAction SilentlyContinue)) {{ $n = [string]$r.Name; if ($n -eq ({id} + '-tcp') -or $n -eq ({id} + '-udp')) {{ $n }} }})
if ($ids.Count -gt 0) {{ Remove-NetFirewallRule -Name $ids }}
ConvertTo-Json -InputObject ([ordered]@{{ ok = $ids }}) -Compress"#,
        id = ps_quote(id)
    );
    firewall_json(&body).map(|_| ())
}

/// Turns off the enabled inbound "allow" rules of one app (by program file
/// name, e.g. `node.exe`) that apply to the network in use. Rules for
/// programs in the Windows folder are never touched. Returns the rules'
/// ids, so [`firewall_app_on`] can turn exactly those back on.
pub fn firewall_app_off(app: &str) -> Result<Vec<String>> {
    if app.is_empty() || app.chars().any(|c| c.is_control() || matches!(c, '\\' | '/')) {
        bail!("{}", crate::t!("'{app}' is not a program file name.", "'{app}' bir program dosyası adı değil."));
    }
    let body = format!(
        r#"$app = {app}
$cur = [int](New-Object -ComObject HNetCfg.FwPolicy2).CurrentProfileTypes
$prog = @{{}}
foreach ($f in @(Get-NetFirewallApplicationFilter -All)) {{ $prog[[string]$f.InstanceID] = [string]$f.Program }}
$ids = @(foreach ($r in @(Get-NetFirewallRule -Direction Inbound -Enabled True -Action Allow)) {{
  $p = $prog[[string]$r.Name]
  if (-not $p -or $p -eq 'Any' -or $p -eq 'System') {{ continue }}
  $x = [Environment]::ExpandEnvironmentVariables($p)
  if ($x.StartsWith($env:SystemRoot + '', [StringComparison]::OrdinalIgnoreCase)) {{ continue }}
  if ([IO.Path]::GetFileName($x) -ine $app) {{ continue }}
  $pr = [int]$r.Profile
  if ($pr -ne 0 -and ($pr -band $cur) -eq 0) {{ continue }}
  [string]$r.Name
}})
if ($ids.Count -gt 0) {{ Disable-NetFirewallRule -Name $ids }}
ConvertTo-Json -InputObject ([ordered]@{{ ok = $ids }}) -Compress"#,
        app = ps_quote(app)
    );
    let ids = firewall_script(&body)?;
    if ids.is_empty() {
        bail!("{}", crate::t!("No incoming-connection rule of {app} can be turned off here.", "{app} için burada kapatılabilecek bir gelen bağlantı kuralı yok."));
    }
    Ok(ids)
}

/// Turns the rules [`firewall_app_off`] turned off back on. Rules that no
/// longer exist are skipped.
pub fn firewall_app_on(_app: &str, ids: &[String]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let list = ids.iter().map(|i| ps_quote(i)).collect::<Vec<_>>().join(",");
    let body = format!(
        r#"$ids = @({list})
$have = @(foreach ($i in $ids) {{ Get-NetFirewallRule -Name $i -ErrorAction SilentlyContinue | ForEach-Object {{ [string]$_.Name }} }})
if ($have.Count -gt 0) {{ Enable-NetFirewallRule -Name $have }}
ConvertTo-Json -InputObject ([ordered]@{{ ok = $have }}) -Compress"#
    );
    firewall_script(&body).map(|_| ())
}

/// Which adapter carries internet traffic (a route lookup for public
/// addresses, nothing is sent) and whether encrypted DNS is on (read-only).
pub fn privacy_routes() -> Result<crate::privacy::Routes> {
    const SCRIPT: &str = r#"$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$v4 = @(Find-NetRoute -RemoteIPAddress 1.1.1.1)[0].InterfaceAlias
$v6 = @(Find-NetRoute -RemoteIPAddress 2606:4700:4700::1111)[0].InterfaceAlias
$p = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Services\Dnscache\Parameters'
$doh = ($p.DohPolicy -eq 2 -or $p.DohPolicy -eq 3 -or $p.EnableAutoDoh -eq 2)
$inuse = @(Get-DnsClientServerAddress | ForEach-Object { $_.ServerAddresses })
foreach ($k in @(Get-ChildItem 'HKLM:\SYSTEM\CurrentControlSet\Services\Dnscache\InterfaceSpecificParameters' -Recurse | Where-Object { $_.PSPath -match 'DohInterfaceSettings\\Doh6?\\' })) {
  $f = (Get-ItemProperty $k.PSPath).DohFlags
  if ($f -and $f -ne 0 -and $inuse -contains $k.PSChildName) { $doh = $true }
}
ConvertTo-Json -InputObject ([ordered]@{ v4 = [string]$v4; v6 = [string]$v6; doh = [bool]$doh }) -Compress"#;
    #[derive(serde::Deserialize)]
    struct Raw {
        v4: Option<String>,
        v6: Option<String>,
        doh: Option<bool>,
    }
    let out = run("powershell", &["-NoProfile", "-NonInteractive", "-Command", SCRIPT])?;
    let r: Raw = serde_json::from_str(out.trim().trim_start_matches('\u{feff}'))?;
    let some = |s: Option<String>| s.filter(|s| !s.is_empty());
    Ok(crate::privacy::Routes { v4: some(r.v4), v6: some(r.v6), encrypted_dns: r.doh })
}
