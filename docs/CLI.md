# Netalp command line

Everything the Netalp app does is also a command: `netalp`. This page lists every command and its options, what it changes on your computer, how to undo it, and how to use it in scripts.

For the app itself, see the [README](../README.md).

## Contents

- [Getting started](#getting-started)
- [Global options](#global-options)
- [Administrator rights](#administrator-rights)
- [Confirmations and scripts](#confirmations-and-scripts)
- [Exit codes](#exit-codes)
- [Command overview](#command-overview)
- [Repair](#repair): `flush`, `renew`, `restart-adapter`, `all`, `check`
- [DNS and proxy](#dns-and-proxy): `dns`, `dns-reset`, `proxy-set`, `proxy-clear`, `backup`, `restore`
- [Tests](#tests): `speed`, `ping`, `trace`, `dns-bench`, `privacy`
- [Monitor](#monitor): `live`, `connections`, `usage`, `history`
- [Networks](#networks): `status`, `wifi`, `adapters`, `ethernet`, `devices`
- [Configure](#configure): `hosts`, `firewall`
- [About](#about): `about`, `licenses`
- [Files Netalp writes](#files-netalp-writes)
- [What goes over the network](#what-goes-over-the-network)
- [Troubleshooting](#troubleshooting)

## Getting started

The `netalp` binary ships next to the app in every release (see [Download](../README.md#download)):

| Platform | Where it is |
|---|---|
| Windows | `netalp.exe` in the extracted zip |
| macOS | `Netalp.app/Contents/MacOS/netalp` |
| Linux | `netalp` in the extracted tarball |

Put that folder on your `PATH` to run `netalp` from anywhere. Built from source, it is `target/release/netalp`.

```console
$ netalp --help            # all commands
$ netalp hosts --help      # one command, with its subcommands
$ netalp hosts add --help  # one subcommand
$ netalp --version
```

The examples on this page use `sudo` where a command needs administrator rights on macOS and Linux. On Windows, run them in a terminal opened with *Run as administrator* instead, and leave out `sudo`.

## Global options

These work with every command, before or after it:

| Option | Meaning |
|---|---|
| `--lang en\|tr` | Output language: English or Turkish. |
| `-y`, `--yes` | Answer "yes" to the confirmation question of commands that change the hosts file, the firewall or History. |
| `-h`, `--help` | Help for the command. |
| `-V`, `--version` | Netalp's version. |

**Language.** Netalp picks the language in this order:

1. `--lang`
2. the `NETALP_LANG` environment variable (`en` or `tr`)
3. the language chosen in the app (Settings › Language)
4. English

```console
$ netalp --lang tr ping 1.1.1.1
$ NETALP_LANG=tr netalp status        # macOS, Linux
PS> $env:NETALP_LANG = "tr"; netalp status   # Windows PowerShell
```

## Administrator rights

Commands that only read work without administrator rights. Commands that change settings need them. Without them, the command stops before changing anything and exits with code `2`.

| Needs administrator rights | Works without |
|---|---|
| `flush`, `renew`, `restart-adapter`, `all` | `check` (without `--fix`) |
| `dns`, `dns-reset`, `proxy-set`, `proxy-clear` | `speed`, `ping`, `trace`, `dns-bench`, `privacy` |
| `status`, `wifi`, `backup`, `restore` | `live`, `connections`, `ethernet`, `devices`, `adapters` |
| `check --fix` | `history`, `usage` (and their subcommands) |
| `hosts add\|remove\|off\|on\|restore` | `hosts` (listing) |
| `firewall off\|on`, `firewall port add\|set\|remove` | `firewall` (listing), `firewall port list` |
| | `about`, `licenses` |

- **Windows:** open Windows Terminal or PowerShell with *Run as administrator*.
- **macOS, Linux:** put `sudo` in front of the command.

> [!NOTE]
> Netalp keeps History and its other files in your user's config folder (see [Files Netalp writes](#files-netalp-writes)). macOS and Linux find that folder from `HOME`. Depending on how `sudo` is set up, a command run with `sudo` may see root's `HOME` and save to root's folder instead. Run `history` and `usage` without `sudo`; they never need it.

## Confirmations and scripts

Some commands are hard to undo by accident, so they ask first:

- `hosts add`, `hosts remove`, `hosts off`, `hosts on`, `hosts restore`
- `firewall off`, `firewall on`
- `firewall port add`, `firewall port set`, `firewall port remove`
- `history off`, `history clear`
- each fix that `check --fix` offers

```console
$ sudo netalp hosts add 0.0.0.0 ads.example.com
Add "0.0.0.0 ads.example.com" to the hosts file? [y/N] y
```

Answer `y` or `yes` (in Turkish, `e` or `evet`). Anything else, including just pressing Enter, cancels: Netalp prints "Cancelled; nothing was changed." and exits with code `0`.

**In scripts**, add `--yes` to skip the question. Without a terminal to ask on (a pipe, cron, CI), these commands stop with an error unless you pass `--yes`, so a script can't change something by accident:

```sh
#!/bin/sh
# Block a list of names; stop at the first error.
set -e
for name in ads.example.com tracker.example.net; do
  sudo netalp --yes hosts add 0.0.0.0 "$name"
done
```

```powershell
# Windows PowerShell, as administrator
netalp --yes hosts add 0.0.0.0 ads.example.com
if ($LASTEXITCODE -ne 0) { throw "netalp failed" }
```

The other commands (`flush`, `dns`, `proxy-set` and so on) don't ask. They run as soon as you start them, like the buttons in the app.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Done. Also used when you answer "no" to a confirmation, and when `history`/`usage` report that History is off. |
| `1` | Error: the message after `❌` says what went wrong. Repair commands also use it when their commands ran but the problem is still there, for example no internet after `renew`. |
| `2` | The command needs administrator rights. |

Command-line mistakes (an unknown command, a missing argument) are reported with a usage hint, also with code `2`. Check the message to tell them apart from a missing-rights error.

## Command overview

| Command | What it does |
|---|---|
| `netalp flush` | Flush the DNS cache |
| `netalp renew` | Release and renew the IP address |
| `netalp restart-adapter` | Turn the connected network adapter off and on again (Windows) |
| `netalp all` | Flush DNS and renew the IP address |
| `netalp check [--fix]` | Check the connection step by step and suggest fixes |
| `netalp dns <provider>` | Switch to Google, Cloudflare or OpenDNS |
| `netalp dns-reset` | Set DNS back to automatic (DHCP) |
| `netalp proxy-set <host> <port> [--bypass <list>]` | Set the system proxy |
| `netalp proxy-clear` | Clear the system proxy |
| `netalp backup` | Show the saved backup of your original DNS/proxy settings |
| `netalp restore` | Put back the DNS/proxy settings you had before Netalp's first change |
| `netalp speed [--history]` | Cloudflare speed test, or the saved results |
| `netalp ping <target> [-n N]` | Delay, jitter and lost packets |
| `netalp trace <target>` | The routers on the way to a host |
| `netalp dns-bench` | Compare your DNS server with public ones |
| `netalp privacy` | What your DNS, VPN, proxy and IPv6 settings reveal |
| `netalp live` | Download and upload speed every second |
| `netalp connections [--listening]` | Apps with network connections |
| `netalp usage [--days N]` | Data per day or hour and per adapter |
| `netalp history [on\|off\|clear\|dismiss]` | Saved checks and repairs; turn saving on or off |
| `netalp status` | The current network status |
| `netalp wifi` | Nearby Wi-Fi networks and the clearest channel |
| `netalp adapters [--all]` | Network adapters and their settings |
| `netalp ethernet [--watch]` | Cable link speed, duplex and error counters |
| `netalp devices [rename\|reset]` | Devices this computer has seen on the local network; give them your own names |
| `netalp hosts [add\|remove\|off\|on\|restore]` | List or change the hosts file |
| `netalp firewall [off\|on <app>]` | Firewall state and rules; turn an app off or on |
| `netalp firewall port [list\|add\|set\|remove]` | Port rules Netalp added (Windows, Linux with ufw) |
| `netalp about` | Version, license and links |
| `netalp licenses` | Netalp's license and third-party notices |

---

## Repair

### `netalp flush`

Flushes the operating system's DNS cache, so names are looked up again. Try it when one site doesn't open or moved to a new server.

```console
$ sudo netalp flush
```

| | |
|---|---|
| Windows | `ipconfig /flushdns` |
| macOS | `dscacheutil -flushcache`, then `killall -HUP mDNSResponder` |
| Linux | `resolvectl flush-caches`, nscd or dnsmasq, whichever is in use |

Nothing to undo: the cache fills again by itself. Afterwards Netalp looks up a name; if names still don't resolve, the command says so and exits with code `1`.

### `netalp renew`

Releases the IP address and asks the router (DHCP server) for one again. Try it after changing routers, or when the computer has an address that starts with `169.254`.

```console
$ sudo netalp renew
```

| | |
|---|---|
| Windows | `ipconfig /release <adapter>`, then `ipconfig /renew <adapter>`, for the adapter in use |
| macOS | `ipconfig set <device> DHCP` |
| Linux | `nmcli`, `dhclient`, `dhcpcd` or `networkctl`, whichever is in use |

The connection drops for a few seconds while this runs. Afterwards Netalp checks the result: the command exits with code `1` if the router gave no address (Windows) or there's still no internet. An adapter with a fixed IP address has nothing to renew (Windows).

### `netalp restart-adapter`

Turns the connected network adapter off and on again, like unplugging it for a moment. Windows only (`Restart-NetAdapter`). Smart repair does this when renewing the IP address didn't help.

```console
PS> netalp restart-adapter
```

The connection drops until the adapter is back, usually a few seconds. Don't run it over a remote connection (Remote Desktop, SSH) that uses the same adapter.

### `netalp all`

`flush`, then `renew`: the app's *Quick repair*.

```console
$ sudo netalp all
```

### `netalp check`

Smart repair: checks the connection one step at a time and names a fix for each problem it finds.

```console
$ netalp check
→ Checking the connection...
  ✓ Adapter
      Connected through Ethernet
  ✓ Router
      Answers in 1.2 ms
  ✓ Internet
      Reachable · 12 ms to 1.1.1.1:443
  ✗ DNS lookups
      Names don't resolve. Your DNS server doesn't answer.
      Fix: netalp dns cloudflare
  – Websites
      …

1 problem(s) found.
Run the fixes with: netalp check --fix
```

| Option | Meaning |
|---|---|
| `--fix` | After the checks, offer the suggested fixes one at a time, with a confirmation, and check again after each. Needs administrator rights. |

- It checks, in order: the adapter, the router, the internet by address, DNS lookups, websites, the proxy, your DNS settings and the firewall.
- `✓` passed, `✗` problem, `–` skipped (for example because an earlier step failed).
- Example output is illustrative; your checks and wording depend on your connection.
- The checks connect to `1.1.1.1` and `8.8.8.8` (and to your proxy, if one is on), look up `example.com`, and send a few ping packets to your router and `1.1.1.1`. If lookups fail or are slow, they also ask your DNS server, Cloudflare, Google and OpenDNS for `example.com` directly, to suggest a server that answers. Nothing else is sent.
- `--fix` goes by the check after each fix, not by whether the commands ran. If a fix didn't help, it offers the next one, such as `restart-adapter` after `renew`. At the end it lists what is solved and what isn't, and exits with code `1` if a problem is left.
- Some problems can't be fixed from this computer, such as a router without internet or an unplugged cable. The check then says what to do.
- With `--yes`, every suggested fix runs without a question:

  ```console
  $ sudo netalp check --fix --yes
  ```

---

## DNS and proxy

Before the first change to DNS or the proxy, Netalp saves your current settings to `network-backup.json` (see [Files Netalp writes](#files-netalp-writes)). `netalp restore` puts them back.

### `netalp dns <provider>`

Sets the DNS servers of your adapters to a public provider.

| Provider | Servers |
|---|---|
| `google` | Google Public DNS: `8.8.8.8`, `8.8.4.4` |
| `cloudflare` | Cloudflare DNS: `1.1.1.1`, `1.0.0.1` |
| `opendns` | Cisco OpenDNS: `208.67.222.222`, `208.67.220.220` |

```console
$ sudo netalp dns cloudflare
```

| | |
|---|---|
| Windows | `netsh interface ipv4` |
| macOS | `networksetup -setdnsservers` |
| Linux | `nmcli`, `resolvectl` or `/etc/resolv.conf` |

From then on, the provider you pick answers your computer's name lookups, under its own privacy policy. Undo with `netalp dns-reset` or `netalp restore`. Not sure which is fastest for you? Run `netalp dns-bench` first.

### `netalp dns-reset`

Sets DNS back to automatic, so your router's (DHCP) servers are used again.

```console
$ sudo netalp dns-reset
```

### `netalp proxy-set <host> <port> [--bypass <list>]`

Sets the system proxy for web traffic.

| Argument / option | Meaning |
|---|---|
| `<host>` | Proxy server name or address |
| `<port>` | Proxy port (1–65535) |
| `--bypass <list>` | Comma-separated addresses that skip the proxy, e.g. `"localhost,127.0.0.1,*.local"` |

```console
$ sudo netalp proxy-set proxy.example.com 8080 --bypass "localhost,127.0.0.1"
```

| | |
|---|---|
| Windows | WinINet settings in the registry, and `netsh winhttp` |
| macOS | `networksetup` web and secure web proxy |
| Linux | `gsettings` (GNOME) and `/etc/profile.d/netfix-proxy.sh` |

Undo with `netalp proxy-clear` or `netalp restore`.

### `netalp proxy-clear`

Removes the system proxy.

```console
$ sudo netalp proxy-clear
```

### `netalp backup`

Shows the DNS and proxy settings Netalp saved before its first change, and when they were saved. Changes nothing.

```console
$ sudo netalp backup
```

### `netalp restore`

Puts back the DNS and proxy settings from the backup.

```console
$ sudo netalp restore
```

---

## Tests

### `netalp speed`

Measures download, upload, latency and jitter on Cloudflare's network (`speed.cloudflare.com`), with the method of Cloudflare's open-source speed test. It also measures latency while downloading and uploading, and rates the connection for video streaming, online gaming and video calls.

```console
$ netalp speed
→ Testing with Cloudflare's speed test (speed.cloudflare.com)...
  Latency...
  Download...
  Upload...
```

| Option | Meaning |
|---|---|
| `--history` | Don't run a test. Show the speed tests saved in the last 30 days instead: averages for Ethernet and Wi-Fi, the slowest time of day once there are enough tests, and the list. Needs History on. |

- Uses about **20 MB to 1.3 GB** of data, depending on your speed. Think twice on a metered connection.
- Runs the system `curl`:
  - Windows: `%SystemRoot%\System32\curl.exe`
  - macOS, Linux: `/usr/bin/curl`, `/bin/curl` or `/usr/local/bin/curl`
- Cloudflare sees your IP address and the test traffic. Unlike Cloudflare's own page, Netalp doesn't send the results to Cloudflare.
- If Cloudflare limits requests (HTTP 429), the test stops and says so. Try again later.
- With History on, each finished test is saved with the connection type only (Ethernet, Wi-Fi or other), never the network name or an address.

```console
$ netalp speed --history
Last 30 days
  Ethernet  9 tests · average ↓ 559 / ↑ 40.6 Mbit/s · 42 ms
  Wi-Fi     5 tests · average ↓ 215 / ↑ 37.8 Mbit/s · 48 ms
  Slowest time of day: 21:00, downloads 24% slower
  …
```

The "slowest time of day" line appears only with enough data: at least 8 tests, in at least 3 different hours with 2 or more tests each, and at least 15% below normal. Each test is compared with the average of its own connection type.

### `netalp ping <target>`

Sends pings, about one per second, and reports delay, jitter and lost packets in plain words.

| Argument / option | Meaning |
|---|---|
| `<target>` | Host name, IPv4 or IPv6 address. IPv6 may be written in brackets: `[2606:4700:4700::1111]`. |
| `-n`, `--count <N>` | Number of pings, 1–500. Default: 10. |

```console
$ netalp ping 1.1.1.1 -n 20
$ netalp ping example.com
$ netalp ping 2606:4700:4700::1111
```

- A name is tried as IPv4 first, then IPv6.
- Windows uses the system's ICMP API. macOS runs `ping` (`ping6` for IPv6). Linux runs `ping` (`ping -6` for IPv6).
- If the computer has no IPv6 connection, Windows says so plainly; macOS and Linux report every ping lost.

### `netalp trace <target>`

Shows every router on the way to a host, with notes such as "Your router" and "Provider network".

```console
$ netalp trace 1.1.1.1
$ netalp trace 2606:4700:4700::1111
```

- Up to 30 hops. A hop with no reply is shown as `*`, which is often normal.
- Windows uses the system's ICMP API. macOS runs `traceroute` (`traceroute6` for IPv6). Linux runs `traceroute`, or `tracepath` if `traceroute` isn't installed, with `-6` for IPv6.

### `netalp dns-bench`

Compares how fast your current DNS server, Google, Cloudflare and OpenDNS answer, and recommends one.

```console
$ netalp dns-bench
```

It looks up 10 popular sites at each server. Nothing changes; switch with `netalp dns <provider>` if you like the result.

### `netalp privacy`

Checks, on this computer only, whether DNS or IPv6 traffic goes around your VPN, who can see your name lookups, and whether encrypted DNS or a proxy is in use.

```console
$ netalp privacy
```

It reads adapter, DNS, proxy and encrypted-DNS settings and asks the system which adapter would carry traffic to a public address. Nothing is sent, nothing is saved.

---

## Monitor

### `netalp live`

Prints the download and upload speed of the adapter in use every second, from the adapter's own counters (all apps). Press **Ctrl+C** to stop. Nothing is saved.

```console
$ netalp live
```

### `netalp connections [--listening]`

Lists apps with open network connections and where they connect.

| Option | Meaning |
|---|---|
| `--listening` | Show apps waiting for incoming connections instead: listening TCP sockets and UDP ports. |

```console
$ netalp connections
$ netalp connections --listening
```

Addresses aren't looked up, and nothing is saved.

### `netalp usage [--days N]`

Shows how much data your adapters moved, from saved History.

| Option | Meaning |
|---|---|
| `--days <N>` | 1–90. `1` shows today by hour; any other number shows the last N days, one line per day. Default: 7. |

```console
$ netalp usage            # last 7 days
$ netalp usage --days 1   # today, by hour
$ netalp usage --days 30
```

Usage is counted only while the Netalp **app** is open with History on, once a minute, from the adapters' byte counters. The command line shows what was saved; it doesn't count by itself.

### `netalp history`

Without a subcommand, shows whether saving is on, where the file is, and the last 20 checks and repairs. With History off, it says how to turn it on.

```console
$ netalp history
History is on: saved on this computer only, for 90 days.
…
12-12 09:15  ✓ Speed test
12-12 09:02  ✓ Flush DNS cache
```

| Subcommand | What it does | Asks first |
|---|---|---|
| `history on` | Start saving. | no |
| `history off` | Stop saving and **delete** everything saved. | yes |
| `history clear` | Delete everything saved; saving stays on. | yes |
| `history dismiss` | Hide the notice about an unreadable history file. The file itself is kept. | no |

What's saved, on this computer only, for 90 days:

- checks and repairs you run, from the app or the command line, with their reports (these can contain local IP addresses, DNS servers and host names you pinged);
- speed test results, with the connection type only;
- hourly download and upload totals per adapter, while the app is open.

Wi-Fi scans are never saved, because they list other people's networks.

If `history.json` can't be read, Netalp keeps it as `history.json.bad` and starts a fresh one. `history`, `usage` and `speed --history` then show a notice until you run `netalp history dismiss`, or press *OK* in the app.

---

## Networks

### `netalp status`

Shows the current IP addresses, gateway, DNS servers and proxy.

```console
$ sudo netalp status
```

### `netalp wifi`

Scans nearby Wi-Fi networks and recommends the clearest channel for your router.

```console
$ sudo netalp wifi
→ Scanning Wi-Fi networks...
=== Wi-Fi networks (11, interface: wlan0) ===
  SSID                               Signal    Ch     Band  Security
* HomeNet                       -48 dBm 100%     6  2.4 GHz  WPA2-Personal
  …
=== Channel advice ===
• "HomeNet" is on channel 6 (2.4 GHz): Congested, 5 other network(s) overlap it.
• Switch your router to channel 1 (Light, 3 overlapping network(s)) for a stronger, more stable connection.
```

- 2.4 GHz overlap is modelled: a network on channel 7 also disturbs channels 3–11. Only channels 1, 6 and 11 are recommended.
- The results stay in memory and aren't saved.
- Windows uses the native WLAN API. macOS uses `system_profiler` (`airport` on older versions). Linux uses `nmcli` or `iw`.

### `netalp adapters [--all]`

Lists network adapters with their status, speed, MAC address, MTU, IPv4 and IPv6 addresses, gateway, DHCP lease and DNS servers.

| Option | Meaning |
|---|---|
| `--all` | Also list disconnected and virtual adapters. |

```console
$ netalp adapters
$ netalp adapters --all
```

### `netalp ethernet [--watch]`

Checks wired adapters: link speed, duplex and error counters, with a plain verdict about the cable.

| Option | Meaning |
|---|---|
| `--watch` | Also watch the error counters for 10 seconds and report new errors. |

```console
$ netalp ethernet --watch
```

### `netalp devices`

Lists devices this computer has already seen on the local network, from the system's neighbor (ARP) table. It doesn't scan the network.

| Subcommand | What it does |
|---|---|
| `devices` | List the devices. |
| `devices rename <ip or MAC> <name>` | Show the device under your own name (up to 40 characters). |
| `devices reset <ip or MAC>` | Drop your name; the router's name shows again. |

```console
$ netalp devices
$ netalp devices rename 192.168.1.31 "Living room TV"
$ netalp devices reset 192.168.1.31
```

Names are kept by MAC address, so they stay when the device gets another IP address. They are saved on this computer only and don't change the device's own name. Phones often use a random MAC address; if it changes, the name is lost. No administrator rights needed; don't use `sudo`, or the name may be saved to root's folder.

---

## Configure

### `netalp hosts`

The hosts file maps names to addresses before DNS is asked. It's often used to block a site (`0.0.0.0 name`) or to give a local device a name.

| Subcommand | What it does |
|---|---|
| `hosts` | List the entries. |
| `hosts add <ip> <name>` | Add `ip name` at the end. Fails if the name is already in an entry that's on. |
| `hosts remove <name>` | Remove a name. A line with only that name is deleted; on a line with other names too, only this name is taken out. |
| `hosts off <name>` | Turn every entry with the name off. The line is commented out with `#netalp-off ` and can be turned on again. |
| `hosts on <name>` | Turn those entries back on. |
| `hosts restore` | Put back the file as it was before Netalp's first change. |

```console
$ netalp hosts
$ sudo netalp hosts add 0.0.0.0 ads.example.com
$ sudo netalp hosts add 192.168.1.20 nas.home
$ sudo netalp hosts off ads.example.com
$ sudo netalp hosts on ads.example.com
$ sudo netalp hosts remove ads.example.com
$ sudo netalp hosts restore
```

- Every change asks first (skip with `--yes`) and flushes the DNS cache afterwards, so it applies right away.
- `off` and `on` act on whole lines: other names on the same line go off or on with it.
- Names are matched without regard to case; a trailing dot is ignored.
- The system's own entries (`localhost` and the like) can't be changed.
- **Your file stays as it is** except for the lines you change: comments, blank lines, unknown lines, line endings (CRLF or LF), the byte order mark, and even bytes that aren't UTF-8 (a comment in an old code page) are written back unchanged.
- Before the first change, the original is copied to `hosts.netalp-original` next to the hosts file. `hosts restore` puts that copy back.
- The file is written to a temporary file in the same folder first, then renamed into place, so an interrupted write can't leave half a file.

| | Hosts file |
|---|---|
| Windows | `C:\Windows\System32\drivers\etc\hosts` |
| macOS, Linux | `/etc/hosts` |

If saving fails on Windows, security software may be protecting the file, or it may be read-only.

### `netalp firewall`

Without a subcommand, shows whether the firewall is on for the network in use (per profile on Windows), and the enabled rules for incoming connections, merged per app, in "Allowed in" and "Blocked" lists. On Windows it also lists the apps Netalp turned off, and on Windows and Linux with ufw the port rules Netalp added.

```console
$ netalp firewall
```

| Subcommand | What it does |
|---|---|
| `firewall off <app>` | Stop incoming connections to one app. |
| `firewall on <app>` | Turn them back on. |

`<app>` is the name `netalp firewall` shows, matched without regard to case. On Windows, `.exe` may be left out (`node` = `node.exe`). On macOS, the app name or its full path works.

```console
> netalp firewall off node.exe          # Windows, as administrator
> netalp firewall on node
$ sudo netalp firewall off Spotify      # macOS
$ sudo netalp firewall on Spotify
```

**Windows**

- `off` turns off the app's enabled **inbound "allow" rules that apply to the network in use**. The rules are disabled, not deleted.
- Their ids are written to `firewall-off.json`, so `on` turns exactly those back on. `on` only works for apps Netalp turned off.
- Rules for programs in the Windows folder, and rules that aren't for one program, are never touched.
- You can check the result in *Windows Defender Firewall with Advanced Security* › *Inbound Rules*.

**macOS**

- `off` blocks the app in the application firewall (`socketfilterfw --blockapp`); `on` allows it again (`--unblockapp`).
- Apps in `/System` and `/usr` can't be changed.
- The firewall itself must be on (System Settings › Network › Firewall) for a block to have an effect.

**Linux**

- App rules are read-only: Netalp reads ufw or firewalld but doesn't change their rules. `firewall off`/`on` explain which tool to use instead.
- With ufw, Netalp can add port rules; see [`netalp firewall port`](#netalp-firewall-port).
- Other setups (plain nftables or iptables) aren't read.

### `netalp firewall port`

Adds rules for incoming connections to ports, and changes or deletes the ones Netalp added. Works on Windows and on Linux with ufw. macOS's application firewall has no port rules, and Netalp doesn't change firewalld.

| Subcommand | What it does |
|---|---|
| `firewall port` or `firewall port list` | List the port rules Netalp added, numbered. |
| `firewall port add <ports>` | Add a rule. |
| `firewall port set <no>` | Change rule `<no>`; only the options you give change. |
| `firewall port remove <no>` | Delete rule `<no>`. |

`<ports>` (and `--port` for `set`) is one port, a list or a range: `25565`, `80,443`, `8000-8010`. Ports go from 1 to 65535, with at most 15 in one rule; a range counts as two. `<no>` is the number `firewall port list` shows.

Options for `add`; without them a rule **allows TCP from the local network only**:

| Option | Meaning |
|---|---|
| `--name <text>` | Name in the list, up to 60 characters, without quotes or `#`. Default: `Port <ports>`. |
| `--udp`, `--both` | UDP, or both TCP and UDP, instead of TCP. |
| `--block` | Block instead of allow. |
| `--anywhere` | From any address instead of only the local network. |

`set` takes `--port`, `--name`, `--tcp`/`--udp`/`--both`, `--allow`/`--block` and `--local`/`--anywhere`.

```console
> netalp firewall port add 25565 --name "Game server"       # Windows, as administrator
> netalp firewall port add 5353 --udp --block --anywhere
> netalp firewall port list
> netalp firewall port set 1 --port 25566
> netalp firewall port remove 2
$ sudo netalp firewall port add 8000-8010 --both           # Linux (ufw)
```

Allowing a port from anywhere opens it to every network, and the question says so. Your router still has to forward the port for the internet to reach it.

**Windows**

- Rules go in the **Netalp** rule group, one per protocol, for every network profile. "Local network only" uses Windows's *Local subnet* address.
- Netalp lists, changes and deletes only rules in that group; it finds them in the firewall itself, so no file is written.
- `set` deletes the old rule and adds the new one with the same id.

**Linux (ufw)**

- Each rule carries the ufw comment `netalp:<id> <name>`, which is how Netalp finds its own rules.
- ufw has no "local network" address, so "local network only" adds one rule per private range: `10.0.0.0/8`, `172.16.0.0/12` and `192.168.0.0/16`.
- ufw must be on (`sudo ufw enable`) for the rules to have an effect.

---

## About

### `netalp about`

Version, license, source code, issue tracker, privacy policy and donation links.

### `netalp licenses`

Netalp's license and the notices of all third-party components. The text is long, so pipe it to a pager:

```console
$ netalp licenses | less
PS> netalp licenses | more
```

---

## Files Netalp writes

Netalp's folder:

| Platform | Folder |
|---|---|
| Windows | `%APPDATA%\netalp` |
| macOS | `~/Library/Application Support/netalp` |
| Linux | `$XDG_CONFIG_HOME/netalp`, or `~/.config/netalp` |

| File | Written by | Contents |
|---|---|---|
| `network-backup.json` | the first `dns`, `dns-reset`, `proxy-set` or `proxy-clear` | Your original DNS and proxy settings, for `restore` |
| `history` | `history on` / `off` | Whether History is on |
| `history.json` | anything, while History is on | Checks, repairs, speed tests, usage totals (90 days) |
| `history.json.bad` | Netalp, when `history.json` can't be read | The unreadable file, kept for you |
| `history-bad-seen` | `history dismiss` | Which `.bad` file's notice you dismissed |
| `firewall-off.json` | `firewall off` (Windows) | Apps Netalp turned off and their rule ids |
| `device-names.json` | `devices rename` / `reset` | Names you gave devices, by MAC address |
| `language`, `theme` | the app's Settings | Your choices |

Outside that folder:

| File | Written by |
|---|---|
| `hosts.netalp-original`, next to the hosts file | the first `hosts` change |
| `/etc/profile.d/netfix-proxy.sh` (Linux) | `proxy-set`, removed by `proxy-clear` |

Delete Netalp's folder to remove everything it saved. Netalp writes no log files.

## What goes over the network

Netalp makes no requests in the background and has no telemetry. Only these commands use the network, and only when you run them:

| Command | Contacts |
|---|---|
| `check` | `1.1.1.1` and `8.8.8.8` (a connection test), your proxy if one is on, a lookup of `example.com` (also at Cloudflare, Google and OpenDNS if lookups fail or are slow), and pings to your router and `1.1.1.1` |
| `flush`, `dns`, `dns-reset`, `renew`, `restart-adapter`, `all` | Afterwards, a lookup of `example.com` and, if needed, a connection to it, `1.1.1.1` or `8.8.8.8`, to see whether it worked |
| `ping`, `trace` | Only the host you name |
| `dns-bench` | The DNS servers it compares, for 10 popular site names |
| `speed` | `speed.cloudflare.com`, about 20 MB to 1.3 GB |
| `renew` | Your router's DHCP server |
| `dns <provider>` | From then on, the provider you chose answers your lookups |

See the [Privacy Policy](../PRIVACY.md) for details.

## Troubleshooting

**"This command requires administrator rights" (exit code 2).** Open the terminal as administrator (Windows) or use `sudo` (macOS, Linux). See [Administrator rights](#administrator-rights).

**"Add --yes to confirm (there's no terminal to ask on)."** The command was started from a script or a pipe, so it can't ask. Add `--yes` if you mean it.

**`history` says History is off, but the app shows it on.** With `sudo`, the command may be looking in root's folder. Run `netalp history` without `sudo`.

**`usage` shows nothing.** Usage is counted only while the app is open with History on. Open the app and leave it running.

**`speed` stops with a Cloudflare limit message.** Cloudflare limits how often a test can run. Wait a while and try again.

**`speed` says curl wasn't found (macOS, Linux).** Install curl from your package manager. Netalp looks only in `/usr/bin`, `/bin` and `/usr/local/bin`, not on your `PATH`, because it runs with administrator rights.

**Pinging an IPv6 address fails right away on Windows.** The computer has no IPv6 connection to that address. Use the name or an IPv4 address.

**`trace` fails on Linux.** Install `traceroute` (or `iputils-tracepath`).

**`firewall on` says Netalp didn't turn the app off (Windows).** `on` only turns back on what `firewall off` turned off. For other rules, use *Windows Defender Firewall with Advanced Security*.

**Something else.** Open an issue at <https://github.com/berksemerci/netalp/issues> with the command, the output (remove anything private, such as addresses or network names) and your operating system.
