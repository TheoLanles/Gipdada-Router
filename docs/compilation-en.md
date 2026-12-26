[← Back to the README](../README.en.md)

# Build and publish

```
cargo test
cargo build --release
./installateurs/construire.ps1
```

`construire.ps1` downloads Inno Setup and WiX into `target/outils` without installing them, and needs .NET 6 or later. To add the ARM64 version: `cargo build --release --target aarch64-pc-windows-msvc`, then `construire.ps1 -ExeArm` followed by the path of the resulting executable. Updates come from this repository; setting `GITHUB_REPOSITORY=owner/project` when compiling chooses another one, and an empty value turns them off. The code and its comments are in French.

Testing without touching the real data: variables `RESEAU_DOSSIER` (another folder) and `RESEAU_COFFRE` (another password vault).

From a console, read-only, with the password in `RESEAU_MDP`: `gipdada-router --lire <livebox|openwrt|miwifi|freebox|sfr|asus|bbox|fritz|mikrotik|unifi|upnp|switch> <IP>`, and `gipdada-router --analyser <IP> [complet]`.

Publishing a version: change `version` in `Cargo.toml`, run `cargo build`, write its section in `CHANGELOG.md`, then push the tag `v` followed by the same number. GitHub compiles, builds the installers and publishes.
