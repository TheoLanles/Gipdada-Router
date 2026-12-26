[← Back to the README](../README.en.md)

# Installation and data

## Installation

Two installers are available in the [latest release](../../../releases/latest), for 64-bit Windows 10 and 11:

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
