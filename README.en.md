# Gipdada-Router

<img src="ressources/icone.png" width="96" alt="Gipdada-Router logo">

🇫🇷 [Français](README.md) · 🇬🇧 English

**A Windows application to manage the Livebox 5 and other home routers, without waiting in front of the screen.**

## Overview

The web interface of the Livebox 5 (the router of the French provider Orange) is slow: each setting has to be validated by the box before moving on to the next one, which means a wait after every change.

Gipdada-Router was designed to address this:

- **Immediate display.** The last known state is shown on opening, while the application queries the box in the background.
- **Queue.** Changes can be made one after another without waiting: the application sends them one by one, in order, and reports when each is complete.
- **Independent handling.** Each router is processed separately: a slow device blocks neither the window nor the others.

The time the Livebox needs to apply a setting is unchanged; only the wait in front of the screen disappears.

The project now supports other routers. A Livebox is not required: a Bbox, a Freebox or an OpenWrt router alone is enough. The full list is in [Supported routers](#supported-routers).

The application is written in [Rust](https://www.rust-lang.org): a lightweight native program, with no embedded browser.

## Interface

The application follows the style of the Windows 11 interface: Mica and Mica Alt effects, system icons and fonts, Windows accent colour, light and dark themes. A plain background without transparency is also available; it is used automatically when transparency effects are turned off in Windows. The interface is available in English and French.

The screenshots below show a fictitious network.

**Home**

Internet status, key figures and anything that needs attention, without opening the router pages.

![Home page](docs/accueil-en.png)

**Network map**

![Network map](docs/carte-en.png)

**Wi-Fi: QR code, password, guest network, bands and channels**

![Wi-Fi page](docs/wifi-en.png)

**Ports open from the Internet**

![Port configuration](docs/ports-en.png)

**Router summary: key figures, update and Ethernet port traffic**

![Router summary](docs/resume-en.png)

**3Com switch ports: status, VLAN, traffic and settings**

![Switch ports](docs/switch-en.png)

**Livebox call log**

![Call log](docs/telephone-en.png)

## Supported routers

✅ yes · ❌ no · ➖ not applicable

|  | Livebox | Bbox | Freebox | SFR Box | OpenWrt, main router | OpenWrt, access point | Ubiquiti UniFi | ASUS | Xiaomi MiWiFi | FRITZ!Box | MikroTik | Others, through UPnP | Managed switches, through SNMP |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: |
| Status and information | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ ¹ | ✅ |
| Connected devices, map | ✅ | ✅ | ✅ | ✅ ² | ✅ | ✅ ² | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ |
| Rename a device on the router ³ | ✅ | ❌ | ✅ | ❌ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ |
| Block Internet for a device | ✅ | ❌ | ✅ | ❌ | ✅ | ➖ | ✅ | ✅ | Wi-Fi only | ✅ | ✅ | ❌ | ❌ |
| Wake-on-LAN | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ | ✅ | ✅ | ✅ ⁶ | ✅ | ✅ | ❌ | ❌ |
| Turn Wi-Fi on or off | ✅ | ✅ | ✅ | ✅ | ✅ ⁴ | ✅ ⁴ | ✅ ⁴ | ✅ ⁴ | ✅ ⁴ | ✅ ⁴ | ✅ ⁴ | ❌ | ➖ |
| Guest Wi-Fi | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ | ❌ | ❌ | ➖ |
| Change the Wi-Fi channel | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ➖ |
| Change the Wi-Fi name and password | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ | ❌ | ❌ | ➖ |
| Hide the Wi-Fi name | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ | ❌ | ❌ | ➖ |
| Wi-Fi security (WPA2, WPA3) | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Pair a device with WPS | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Wi-Fi schedule | ✅ | ✅ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Guest Wi-Fi duration | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Wi-Fi power and channel width | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ➖ |
| Nearby Wi-Fi networks | ❌ | ✅ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Disconnect a device from the Wi-Fi | ❌ | ❌ | ❌ | ❌ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Wi-Fi QR code and password | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ | ➖ |
| Open and close ports | ✅ | ✅ | ✅ | ❌ | ✅ | ➖ | ✅ | ✅ | ✅ ⁶ | ✅ | ✅ | ✅ | ➖ |
| Disable a rule without deleting it | ✅ | ✅ | ✅ | ❌ | ✅ | ➖ | ✅ | ❌ | ❌ | ✅ | ✅ | ❌ | ➖ |
| Edit a port that is already open | ✅ ¹¹ | ✅ ¹¹ | ✅ | ❌ | ✅ | ➖ | ✅ | ✅ ¹¹ | ✅ ¹¹ ⁶ | ✅ ¹¹ | ✅ | ✅ ¹¹ | ➖ |
| IPv6 openings | ✅ | ❌ | ❌ | ❌ | ❌ | ➖ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Firewall level | ✅ | ❌ | ❌ | ❌ | ❌ | ➖ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Custom firewall rules | ✅ | ❌ | ❌ | ❌ | ✅ | ➖ | ❌ | ❌ | ❌ | ❌ | ✅ | ❌ | ➖ |
| Ping answer, DMZ | ✅ | ✅ | ✅ | ❌ | ✅ | ➖ | ❌ | ✅ | DMZ ⁶ | ❌ | ✅ | ❌ | ➖ |
| Turn UPnP on or off | ✅ | ✅ | ✅ | ❌ | ✅ ⁵ | ➖ | ❌ | ✅ | ✅ ⁶ | ❌ | ✅ | ❌ | ➖ |
| Reserved addresses (DHCP) | ✅ | ✅ | ✅ | ❌ | ✅ | ➖ | ✅ | ✅ | ✅ ⁶ | ❌ | ✅ | ❌ | ➖ |
| Range of addresses handed out | ✅ | ✅ | ✅ | ❌ | ✅ | ➖ | ❌ | ❌ | ✅ ⁶ | ❌ | ❌ | ❌ | ➖ |
| DynDNS | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Backup, restart history | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| Wi-Fi standards supported | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ ⁷ | ✅ | ✅ | ❌ | ➖ |
| Ethernet ports: speed, live traffic | ✅ | ❌ | ✅ | ❌ | ✅ | ✅ | ✅ | ❌ | plugged in or not | ✅ ⁸ | ✅ | ❌ | ✅ |
| Call log (read-only) | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Router name | ❌ | ❌ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ |
| Router update: search, installation | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ |
| Backup of the settings on the PC | ❌ | ❌ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ |
| TV boxes: link, signal, status | ✅ | ✅ ¹⁰ | ✅ | ✅ ¹⁰ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Wi-Fi repeaters and their devices | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ➖ |
| Services, router log, time zone | ❌ | ❌ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | time zone | ❌ | ❌ | ❌ | ❌ |
| Indicator lights | ✅ ¹² | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ |
| Ports of a switch: on or off, name, speed, VLAN | ➖ | ➖ | ➖ | ➖ | ➖ | ➖ | ➖ | ➖ | ➖ | ➖ | ➖ | ➖ | 3Com |
| Restart | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | 3Com |
| **Tested on a real device** | Livebox 5 | API reading only ⁹ | ❌ | ❌ | ❌ | Xiaomi AX3000T | ❌ | ❌ | Mi Router 4A | ❌ | ❌ | reading only | 3Com switch, reading |

1. Connection status and public IP address only.
2. Devices on this router's own Wi-Fi only.
3. When the router cannot store a name, the application can store it on the PC.
4. Band by band; on UniFi, network by network.
5. If the `miniupnpd` package is installed.
6. When the Xiaomi router is the main router, not an access point.
7. Depending on the model.
8. All ports counted together.
9. Formats taken from a Wi-Fi 7 Bbox (F@st5696b). Settings have not been tried on a real one yet.
10. Recognised by their type or name; the router does not say whether they are on or on standby.
11. The old rule is deleted, then created again with the changes; if that fails, the old one is put back.
12. Livebox 6 and 7 only.

**Managed switches (HP, Dell, 3Com, Cisco…)**: the application finds them on the network and shows their ports, speed, traffic, errors and the devices plugged into each port. SNMP (v1 or v2c) must be enabled for reading on the switch. With the account of a 3Com switch, it can also turn a port on or off, change its name, speed and VLAN, and restart the switch. It uses SSH, or Telnet (not encrypted) when SSH is not available. Other brands are only read. Tried for real on a 3Com switch, for reading; changes have only been tried on a simulated switch.

**Known limitations**

- On real devices, reading and renaming are the main functions verified so far. Support for Bbox, Freebox, SFR Box, OpenWrt as main router, Ubiquiti UniFi, ASUS, FRITZ!Box and MikroTik is based on their documentation and has only been tested with simulated routers (for the Bbox, using answers taken from a real one). Feedback from real models is welcome in the [Issues](../../issues).
- "Others": TP-Link, Netgear and any router with UPnP enabled.
- A router whose page only answers over HTTPS is not recognised yet, except the Bbox and UniFi consoles.
- Bbox (Bouygues Telecom): the connection uses HTTPS and the certificate is verified; an older model that only answered over HTTP is not supported. Blocking Internet is not offered, because the box applies it through a schedule shared by several devices. A new name is stored on the PC, because saving it on the box would also fix the device's IP address. Wi-Fi repeaters appear on the map with their devices, read-only.
- Ubiquiti: UniFi consoles, UniFi OS Server (port 11443) and standalone controller (port 8443), with a local administrator account without two-factor authentication. EdgeRouter and airMAX are not supported. The console's certificate is not verified, because the console signs it itself.
- Telephone: the application only displays the call log and the state of the line. It contains no command to call, ring or delete a call.
- TV boxes and repeaters: read-only. The application sends no remote-control key and does not wake a TV box on standby. Only the detection of an Orange TV box by a Livebox 5 has been checked on real hardware; repeaters of other brands have only been tried on simulated routers.
- Router update: the date and the search were read on real hardware, but installation has only been tried on simulated routers. The Livebox cannot search without installing. On OpenWrt, the new software is built by the official OpenWrt service with the packages already installed, and its checksum is verified before installation.
- The application asks for confirmation before any action that causes an interruption.

## Installation

Two installers are available in the [latest release](../../releases/latest), for 64-bit Windows 10 and 11:

- `…-setup.exe`: classic installer, for x64 and ARM64 PCs (the right version is chosen automatically)
- `…-x64.msi`: Windows Installer package, x64 version only (its screens are in French); on an ARM PC with Windows 11, it runs through emulation

Installation can cover the whole PC (default, requires an administrator account) or the current user only. As the files are not signed, Windows SmartScreen may display a warning: select "More info", then "Run anyway".

On first launch, the **Find my routers** button detects the devices on the network. The desired routers can then be added and their credentials entered. The language follows Windows and can be changed in the settings.

The application checks for a new version at startup and then every 6 hours, downloads it in the background and compares its checksum with the one from GitHub and the one in `SHA256SUMS.txt`. Data is always preserved. Installation depends on the initial choice:

- **for the current user**: the update installs by itself when the application closes, or immediately with the button shown on the left;
- **for the whole PC**: the button starts the installation, because Windows asks for an administrator's approval.

Automatic updates can be turned off in the settings.

Each release contains a `SHA256SUMS.txt` file. To check a downloaded installer: run `Get-FileHash file.exe` in PowerShell and compare the result.

## Data and privacy

The application only communicates with the routers and devices on the local network, except for the update check on GitHub, which can be turned off in the settings.

- Settings, last reads, log and scans: `%LOCALAPPDATA%\ControleReseau\`
- Router passwords: Windows Credential Manager ("ControleReseau" service)
- SSH keys of 3Com switches already seen: `ssh_connus`, in the first folder above. If a key changes, nothing is sent to the switch
- Call log: displayed only, never saved on the PC.
- Wi-Fi keys: never saved by the app. An image saved to Downloads stays there.

## Scanning with Nmap

The "Scan" page looks for a device's open ports with [Nmap](https://nmap.org), created by Gordon "Fyodor" Lyon and developed by the Nmap Project. Nmap must be installed separately: this project neither ships nor downloads it, and all other functions remain available without it. Scans must be limited to one's own network; the application only accepts local addresses.

## Build

```
cargo test
cargo build --release
./installateurs/construire.ps1
```

`construire.ps1` downloads Inno Setup and WiX into `target/outils` without installing them, and needs .NET 6 or later. To add the ARM64 version: `cargo build --release --target aarch64-pc-windows-msvc`, then `construire.ps1 -ExeArm` followed by the path of the resulting executable. Updates come from this repository; setting `GITHUB_REPOSITORY=owner/project` when compiling chooses another one, and an empty value turns them off. The code and its comments are in French.

Testing without touching the real data: variables `RESEAU_DOSSIER` (another folder) and `RESEAU_COFFRE` (another password vault).

From a console, read-only, with the password in `RESEAU_MDP`: `gipdada-router --lire <livebox|openwrt|miwifi|freebox|sfr|asus|bbox|fritz|mikrotik|unifi|upnp|switch> <IP>`, and `gipdada-router --analyser <IP> [complet]`.

Publishing a version: change `version` in `Cargo.toml`, run `cargo build`, write its section in `CHANGELOG.md`, then push the tag `v` followed by the same number. GitHub compiles, builds the installers and publishes.

## Contributing

Feedback and fixes are welcome in the [Issues](../../issues) and [Pull requests](../../pulls), especially for routers that have not been tested on a real device yet. A capture of the router's answers, without passwords, Wi-Fi keys or personal addresses, helps a lot.

- **[TheoLanles](https://github.com/TheoLanles)**: support for the Bbox and its repeaters, based on a Wi-Fi 7 Bbox, and for UniFi OS Server.

## Credits

- **[Nmap](https://nmap.org)**: device scans. © Nmap Software LLC, under the [Nmap Public Source License](https://nmap.org/npsl/). Nmap is a trademark of Nmap Software LLC. This project runs the program installed on the PC; it is neither affiliated with Nmap nor endorsed by its authors.
- **[Dashboard Icons](https://github.com/homarr-labs/dashboard-icons)** (Homarr Labs): brand logos, under [Apache 2.0](ressources/routeurs/LICENSE).
- **[egui](https://github.com/emilk/egui)**: the interface, and the other Rust libraries listed in [Cargo.toml](Cargo.toml).
- **[Inno Setup](https://jrsoftware.org/isinfo.php)** and **[WiX](https://wixtoolset.org)**: the installers.

Livebox and Orange, Bbox and Bouygues Telecom, Freebox and Free, SFR, OpenWrt, Ubiquiti UniFi, ASUS, Xiaomi, FRITZ!Box, MikroTik and the other names and logos belong to their owners. They are only used to recognise the routers. This project is not affiliated with any of these brands.

## Licence

[MIT](LICENSE) for this project's code. Nmap and the logos keep their own.
