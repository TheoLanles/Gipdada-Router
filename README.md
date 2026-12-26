<p align="center">
  <img src="ressources/icone.png" width="128" alt="Logo de Gipdada-Router">
</p>

<h1 align="center">Gipdada-Router</h1>

<p align="center"><b>Ta box, tes routeurs et tes switchs dans une seule application Windows.</b></p>

<p align="center">
  <a href="../../releases/latest"><img src="https://img.shields.io/github/v/release/stevSTANY/Gipdada-Router?label=version&color=1f5fd0" alt="Dernière version"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-1f5fd0" alt="Windows 10 et 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-MIT-1f5fd0" alt="Licence MIT"></a>
</p>

<p align="center">
  <a href="../../releases/latest"><b>Télécharger</b></a> · <a href="docs/routeurs-fr.md">Routeurs compatibles</a> · <a href="CHANGELOG.md">Changelog</a> · <a href="README.en.md">English</a>
</p>

<img src="docs/accueil-fr.png" alt="Page d'accueil">

- **Affichage immédiat** : la dernière lecture s'affiche dès l'ouverture.
- **Réglages à la suite** : l'application les envoie un par un, sans t'obliger à attendre la box.
- **Routeurs indépendants** : un appareil lent ne bloque pas les autres.
- **Style Windows 11** : thème clair ou sombre, en français ou en anglais.

## Aperçu

Les captures montrent un réseau fictif.

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/carte-fr.png" alt="Carte du réseau"><br><b>Carte du réseau</b><br>Qui est relié à quel routeur.</td>
    <td width="50%" valign="top"><img src="docs/wifi-fr.png" alt="Wi-Fi"><br><b>Wi-Fi</b><br>QR code, mot de passe, réseau invité, bandes et canaux.</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/ports-fr.png" alt="Ports"><br><b>Ports</b><br>Ce qui est ouvert depuis Internet, et vers quel appareil.</td>
    <td width="50%" valign="top"><img src="docs/resume-fr.png" alt="Résumé"><br><b>Résumé</b><br>Chiffres clés, mise à jour et débit des prises.</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/switch-fr.png" alt="Switch"><br><b>Switch</b><br>État, VLAN et trafic de chaque port.</td>
    <td width="50%" valign="top"><img src="docs/telephone-fr.png" alt="Appels"><br><b>Appels</b><br>Le journal des appels de la Livebox.</td>
  </tr>
</table>

## Installation

Pour Windows 10 et 11, en 64 bits.

1. Télécharge le fichier `setup.exe` de la [dernière version](../../releases/latest).
2. Lance-le. Si Windows affiche un avertissement, choisis « Informations complémentaires », puis « Exécuter quand même » : les fichiers ne sont pas signés.
3. Dans l'application, clique sur **Chercher mes routeurs**.

## Routeurs compatibles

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

Livebox, Bbox, Freebox, box SFR, OpenWrt, UniFi, ASUS, Xiaomi, FRITZ!Box, MikroTik, switchs gérés par SNMP et autres box par UPnP.

| Routeur | Essayé sur un vrai appareil |
| --- | --- |
| Livebox | Livebox 5 |
| Xiaomi MiWiFi | Mi Router 4A |
| OpenWrt | Xiaomi AX3000T, en point d'accès |
| Bbox | Bbox Wi-Fi 7, en lecture |
| Ubiquiti UniFi | UniFi OS Server, en lecture |
| Switchs gérés | 3Com, en lecture |
| Autres, par UPnP | Lecture seulement |
| Freebox, box SFR, ASUS, FRITZ!Box, MikroTik | Pas encore : routeurs simulés seulement |

Le [tableau complet](docs/routeurs-fr.md) dit ce qui marche sur chaque routeur, et les limites connues.

## En savoir plus

- [Routeurs compatibles, fonction par fonction](docs/routeurs-fr.md)
- [Installation, mises à jour, données et Nmap](docs/installation-fr.md)
- [Compiler et publier](docs/compilation-fr.md)
- [Changelog](CHANGELOG.md)

## Contributions

Les retours et les corrections sont bienvenus dans les [Issues](../../issues) et les [Pull requests](../../pulls), en particulier pour les routeurs qui n'ont pas encore été testés sur un appareil réel. Un relevé des réponses du routeur, sans mot de passe, clé Wi-Fi ni adresse personnelle, aide beaucoup.

- **[TheoLanles](https://github.com/TheoLanles)** : prise en charge de la Bbox et de ses répéteurs, d'après une Bbox Wi-Fi 7, et d'UniFi OS Server.

## Crédits et licence

Écrit en [Rust](https://www.rust-lang.org/fr) avec [egui](https://github.com/emilk/egui). Code sous licence [MIT](LICENSE). Les projets utilisés et les marques sont dans les [crédits](docs/credits-fr.md). Ce projet n'est lié à aucune des marques citées.
