<p align="center">
  <img src="ressources/icone.png" width="128" alt="Gipdada-Router logo">
</p>

<h1 align="center">Gipdada-Router</h1>

<p align="center"><b>Your box, routers and switches in a single Windows application.</b></p>

<p align="center">
  <a href="../../releases/latest"><img src="https://img.shields.io/github/v/release/stevSTANY/Gipdada-Router?label=version&color=1f5fd0" alt="Latest version"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-1f5fd0" alt="Windows 10 and 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-MIT-1f5fd0" alt="MIT licence"></a>
</p>

<p align="center">
  <a href="../../releases/latest"><b>Download</b></a> · <a href="docs/routeurs-en.md">Supported routers</a> · <a href="CHANGELOG.md">Changelog</a> · <a href="README.md">Français</a>
</p>

<img src="docs/accueil-en.png" alt="Home page">

- **Immediate display**: the last known state is shown on opening.
- **Changes in a row**: the application sends them one by one, so you don't have to wait for the router.
- **Independent routers**: a slow device does not block the others.
- **Windows 11 style**: light or dark theme, in English or French.

## Overview

The screenshots show a fictitious network.

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/carte-en.png" alt="Network map"><br><b>Network map</b><br>Who is connected to which router.</td>
    <td width="50%" valign="top"><img src="docs/wifi-en.png" alt="Wi-Fi"><br><b>Wi-Fi</b><br>QR code, password, guest network, bands and channels.</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/ports-en.png" alt="Ports"><br><b>Ports</b><br>What is open from the Internet, and to which device.</td>
    <td width="50%" valign="top"><img src="docs/resume-en.png" alt="Summary"><br><b>Summary</b><br>Key figures, update and Ethernet port traffic.</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/switch-en.png" alt="Switch"><br><b>Switch</b><br>Status, VLAN and traffic of each port.</td>
    <td width="50%" valign="top"><img src="docs/telephone-en.png" alt="Calls"><br><b>Calls</b><br>The call log of the Livebox.</td>
  </tr>
</table>

## Installation

For Windows 10 and 11, 64-bit.

1. Download the `setup.exe` file from the [latest version](../../releases/latest).
2. Run it. If Windows shows a warning, select "More info", then "Run anyway": the files are not signed.
3. In the application, click **Find my routers**.

## Supported routers

<p align="center">
  <img src="ressources/routeurs/orange.svg" height="36" alt="Livebox">&nbsp;&nbsp;&nbsp;
  <img src="ressources/routeurs/bouygues.svg" height="36" alt="Bbox, Bouygues Telecom">&nbsp;&nbsp;&nbsp;
  <img src="ressources/routeurs/free.svg" height="36" alt="Freebox">&nbsp;&nbsp;&nbsp;
  <img src="ressources/routeurs/openwrt.svg" height="36" alt="OpenWrt">&nbsp;&nbsp;&nbsp;
  <img src="ressources/routeurs/unifi.svg" height="36" alt="UniFi">&nbsp;&nbsp;&nbsp;
  <img src="ressources/routeurs/asus.svg" height="36" alt="ASUS">&nbsp;&nbsp;&nbsp;
  <img src="ressources/routeurs/xiaomi.svg" height="36" alt="Xiaomi">&nbsp;&nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="ressources/routeurs/fritzbox-sombre.svg"><img src="ressources/routeurs/fritzbox.svg" height="36" alt="FRITZ!Box"></picture>&nbsp;&nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="ressources/routeurs/mikrotik-sombre.svg"><img src="ressources/routeurs/mikrotik.svg" height="36" alt="MikroTik"></picture>
</p>

Livebox, Bbox, Freebox, SFR Box, OpenWrt, UniFi, ASUS, Xiaomi, FRITZ!Box, MikroTik, managed switches through SNMP and other routers through UPnP.

| Router | Tested on a real device |
| --- | --- |
| Livebox | Livebox 5 |
| Xiaomi MiWiFi | Mi Router 4A |
| OpenWrt | Xiaomi AX3000T, as an access point |
| Bbox | Wi-Fi 7 Bbox, reading |
| Ubiquiti UniFi | UniFi OS Server, reading |
| Managed switches | 3Com, reading |
| Others, through UPnP | Reading only |
| Freebox, SFR Box, ASUS, FRITZ!Box, MikroTik | Not yet: simulated routers only |

The [full table](docs/routeurs-en.md) shows what works on each router, and the known limits.

## Learn more

- [Supported routers, feature by feature](docs/routeurs-en.md)
- [Installation, updates, data and Nmap](docs/installation-en.md)
- [Build and publish](docs/compilation-en.md)
- [Changelog](CHANGELOG.md)

## Contributing

Feedback and fixes are welcome in the [Issues](../../issues) and [Pull requests](../../pulls), especially for routers that have not been tested on a real device yet. A capture of the router's answers, without passwords, Wi-Fi keys or personal addresses, helps a lot.

- **[TheoLanles](https://github.com/TheoLanles)**: support for the Bbox and its repeaters, based on a Wi-Fi 7 Bbox, and for UniFi OS Server.

## Credits and licence

Written in [Rust](https://www.rust-lang.org) with [egui](https://github.com/emilk/egui). Code under the [MIT](LICENSE) licence. The projects used and the brands are listed in the [credits](docs/credits-en.md). This project is not affiliated with any of the brands mentioned.
