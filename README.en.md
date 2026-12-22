# Gipdada-Router

<img src="ressources/icone.png" width="96" alt="Gipdada-Router logo">

[Français](README.md) · English

**A Windows app to control your Livebox 5, and the other routers in your home, without the waiting.**

## Why

The web interface of the Livebox 5 (the router of the French provider Orange) is slow. Each setting has to be validated by the box before you can move on to the next one, and you have to wait in front of the page every time.

Gipdada-Router was made to fix that:

- **The last read stays on screen.** Everything shows up as soon as you open the app, while it reads the box again in the background.
- **A queue.** Make your changes one after another without waiting: the app sends them one by one, in order, and tells you when each is done.
- **A slow router blocks nothing.** Each one is handled separately, so the window stays smooth.

The Livebox still takes the same time to apply a setting: what goes away is the waiting in front of the screen.

The project then opened up to other routers. No Livebox is required: a Freebox or an OpenWrt router alone is enough.

![Home page, with sample data](docs/accueil-en.png)

![Network map, with sample data](docs/carte-en.png)

## Supported routers

✅ yes · ❌ no · ➖ not applicable

| | Livebox | Freebox | OpenWrt, main router | OpenWrt, access point | Xiaomi MiWiFi | SFR Box | Others, through UPnP |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | :-: |
| Status and information | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ ¹ |
| Connected devices, map | ✅ | ✅ | ✅ | ✅ ² | ✅ | ✅ ² | ❌ |
| Rename a device on the router ³ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ |
| Block Internet for a device | ✅ | ✅ | ✅ | ➖ | ❌ | ❌ | ❌ |
| Wake-on-LAN | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ |
| Turn Wi-Fi on or off | ✅ | ✅ | ✅ ⁴ | ✅ ⁴ | ❌ | ✅ | ❌ |
| Guest Wi-Fi | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| Change the Wi-Fi channel | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ |
| Wi-Fi QR code and sharing | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ |
| Open and close ports | ✅ | ✅ | ✅ | ➖ | ❌ | ❌ | ✅ |
| Disable a rule without deleting it | ✅ | ✅ | ✅ | ➖ | ❌ | ❌ | ❌ |
| Firewall level | ✅ | ❌ | ❌ | ➖ | ❌ | ❌ | ❌ |
| Ping answer, DMZ | ✅ | ✅ | ✅ | ➖ | ❌ | ❌ | ❌ |
| Turn UPnP on or off | ✅ | ✅ | ✅ ⁵ | ➖ | ❌ | ❌ | ❌ |
| Reserved addresses (DHCP) | ✅ | ✅ | ✅ | ➖ | ❌ | ❌ | ❌ |
| Restart | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ |
| **Tried on a real device** | Livebox 5 | ❌ | ❌ | Xiaomi AX3000T | Mi Router 4A | ❌ | reading only |

1. Connection status and public IP address only.
2. Devices on this router's own Wi-Fi only.
3. When the router cannot store a name, the app can remember it on the PC.
4. Band by band.
5. If the `miniupnpd` package is installed.

**Good to know before trying**

- On real devices, mostly reading and renaming have been checked. Freebox, SFR Box and OpenWrt as main router were written from their documentation and tested against fake routers. Feedback from real models is welcome in the [Issues](../../issues).
- "Others": Bbox, TP-Link, ASUS, Netgear and any router with UPnP enabled.
- A router whose page only answers over HTTPS is not recognised yet.
- The app contains no telephony command, and asks for confirmation before cutting anything off.

## Install

Download one of the two files from the [latest release](../../releases/latest), for 64-bit Windows 10 or 11:

- `…-x64-setup.exe`: classic installer
- `…-x64.msi`: the same as a Windows Installer package (its screens are in French)

Both can install for the whole PC (default, needs an administrator account) or for your account only. They are not signed: Windows SmartScreen may ask you to click "More info", then "Run anyway".

On first launch, click **Find my routers**, add yours and sign in. The interface is in English or French, following Windows or your choice in Settings.

At startup the app checks for a new version, downloads it and verifies its checksum. Nothing installs without a click, and your data is kept.

## Data

Nothing is sent anywhere but to your routers, except the update check on GitHub, which can be turned off in Settings.

- Settings, last reads, log and scans: `%LOCALAPPDATA%\ControleReseau\`
- Router passwords: Windows Credential Manager ("ControleReseau" service)
- Wi-Fi keys: never saved by the app. A shared connection file is erased on exit; an image saved to Downloads stays there.

## Scanning with Nmap

The "Scan" page looks for a device's open ports with [Nmap](https://nmap.org), created by Gordon "Fyodor" Lyon and developed by the Nmap Project. You install it yourself: this project neither ships nor downloads it, and everything else works without it. Only scan your own network: the app only accepts home addresses.

## Build

```
cargo test
cargo build --release
./installateurs/construire.ps1
```

`construire.ps1` downloads Inno Setup and WiX into `target/outils` without installing them, and needs .NET 6 or later. The code and its comments are in French.

## Credits

- **[Nmap](https://nmap.org)**: device scans. © Nmap Software LLC, under the [Nmap Public Source License](https://nmap.org/npsl/). Nmap is a trademark of Nmap Software LLC. This project runs the program installed on the PC; it is neither affiliated with Nmap nor endorsed by its authors.
- **[Dashboard Icons](https://github.com/homarr-labs/dashboard-icons)** (Homarr Labs): brand logos, under [Apache 2.0](ressources/routeurs/LICENSE).
- **[egui](https://github.com/emilk/egui)**: the interface, and the other Rust libraries listed in [Cargo.toml](Cargo.toml).
- **[Inno Setup](https://jrsoftware.org/isinfo.php)** and **[WiX](https://wixtoolset.org)**: the installers.

Livebox and Orange, Freebox and Free, SFR, Xiaomi, OpenWrt and the other names and logos belong to their owners. They are only used to recognise the routers. This project is not affiliated with any of these brands.

## Licence

[MIT](LICENSE) for this project's code. Nmap and the logos keep their own.
