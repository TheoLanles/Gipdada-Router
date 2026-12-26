[← Retour au README](../README.md)

# Compiler et publier

```
cargo test
cargo build --release
./installateurs/construire.ps1
```

`construire.ps1` télécharge Inno Setup et WiX dans `target/outils` sans les installer, et demande .NET 6 ou plus récent. Pour ajouter la version ARM64 : `cargo build --release --target aarch64-pc-windows-msvc`, puis `construire.ps1 -ExeArm` suivi du chemin de l'exécutable obtenu. Les mises à jour viennent de ce dépôt ; `GITHUB_REPOSITORY=propriétaire/projet` au moment de compiler en choisit un autre, une valeur vide les désactive.

Essais sans toucher aux vraies données : variables `RESEAU_DOSSIER` (autre dossier) et `RESEAU_COFFRE` (autre coffre de mots de passe).

En console, lecture seule, mot de passe dans `RESEAU_MDP` : `gipdada-router --lire <livebox|openwrt|miwifi|freebox|sfr|asus|bbox|fritz|mikrotik|unifi|upnp|switch> <IP>`, et `gipdada-router --analyser <IP> [complet]`.

Publication d'une version : modifier `version` dans `Cargo.toml`, lancer `cargo build`, écrire son passage dans `CHANGELOG.md`, puis pousser l'étiquette `v` suivie du même numéro. GitHub compile, construit les installateurs et publie.
