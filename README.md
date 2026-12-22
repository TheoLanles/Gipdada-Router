# Gipdada-Router

<img src="ressources/icone.png" width="96" alt="Logo de Gipdada-Router">

Français · [English](README.en.md)

**Une application Windows pour contrôler sa Livebox 5, et les autres routeurs de la maison, sans attendre.**

## Pourquoi

L'interface web de la Livebox 5 est lente. Chaque réglage doit être validé par la box avant de pouvoir passer au suivant, et il faut attendre devant la page à chaque fois.

Gipdada-Router est né pour régler ça :

- **La dernière lecture reste à l'écran.** Tout s'affiche dès l'ouverture, pendant que l'application relit la box en arrière-plan.
- **Une file d'attente.** Tu enchaînes tes modifications sans attendre : l'application les envoie une par une, dans l'ordre, et te dit quand chacune est faite.
- **Un routeur lent ne bloque rien.** Chacun est géré à part, la fenêtre reste fluide.

La Livebox met toujours le même temps à appliquer un réglage : c'est l'attente devant l'écran qui disparaît.

Le projet s'est ensuite ouvert aux autres routeurs. Aucune Livebox n'est nécessaire : une Freebox ou un routeur OpenWrt seul suffit.

![Accueil, avec des données d'exemple](docs/accueil-fr.png)

![Cartographie du réseau, avec des données d'exemple](docs/carte-fr.png)

## Routeurs compatibles

✅ oui · ❌ non · ➖ sans objet

| | Livebox | Freebox | OpenWrt, routeur principal | OpenWrt, point d'accès | Xiaomi MiWiFi | Box SFR | Autres, par UPnP |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | :-: |
| État et informations | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ ¹ |
| Appareils connectés, carte | ✅ | ✅ | ✅ | ✅ ² | ✅ | ✅ ² | ❌ |
| Renommer un appareil sur le routeur ³ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ |
| Bloquer Internet pour un appareil | ✅ | ✅ | ✅ | ➖ | ❌ | ❌ | ❌ |
| Réveil à distance (Wake-on-LAN) | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ |
| Allumer ou éteindre le Wi-Fi | ✅ | ✅ | ✅ ⁴ | ✅ ⁴ | ❌ | ✅ | ❌ |
| Wi-Fi invité | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| Changer de canal Wi-Fi | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ |
| QR code et partage du Wi-Fi | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ |
| Ouvrir et fermer des ports | ✅ | ✅ | ✅ | ➖ | ❌ | ❌ | ✅ |
| Désactiver une règle sans la supprimer | ✅ | ✅ | ✅ | ➖ | ❌ | ❌ | ❌ |
| Niveau du pare-feu | ✅ | ❌ | ❌ | ➖ | ❌ | ❌ | ❌ |
| Réponse au ping, DMZ | ✅ | ✅ | ✅ | ➖ | ❌ | ❌ | ❌ |
| Activer ou couper l'UPnP | ✅ | ✅ | ✅ ⁵ | ➖ | ❌ | ❌ | ❌ |
| Adresses réservées (DHCP) | ✅ | ✅ | ✅ | ➖ | ❌ | ❌ | ❌ |
| Redémarrer | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ |
| **Essayé sur un vrai appareil** | Livebox 5 | ❌ | ❌ | Xiaomi AX3000T | Mi Router 4A | ❌ | lecture seulement |

1. État de la connexion et adresse IP publique seulement.
2. Appareils en Wi-Fi sur ce routeur seulement.
3. Quand le routeur ne sait pas garder un nom, l'application peut le retenir sur le PC.
4. Bande par bande.
5. Si le paquet `miniupnpd` est installé.

**À savoir avant d'essayer**

- Sur les vrais appareils, ce sont surtout les lectures et le changement de nom qui ont été vérifiés. Freebox, box SFR et OpenWrt en routeur principal sont écrits d'après leur documentation et essayés contre de faux routeurs. Un retour sur un vrai modèle est bienvenu dans les [Issues](../../issues).
- « Autres » : Bbox, TP-Link, ASUS, Netgear et toute box dont l'UPnP est activé.
- Un routeur dont la page ne répond qu'en HTTPS n'est pas encore reconnu.
- L'application ne contient aucune commande de téléphonie, et demande confirmation avant de couper quelque chose.

## Installer

Télécharge l'un des deux fichiers dans les [versions publiées](../../releases/latest), pour Windows 10 ou 11 en 64 bits :

- `…-x64-setup.exe` : installateur classique
- `…-x64.msi` : même chose au format Windows Installer

Les deux proposent tout le PC (par défaut, demande un compte administrateur) ou seulement ton compte. Ils ne sont pas signés : Windows SmartScreen peut demander « Informations complémentaires », puis « Exécuter quand même ».

Au premier lancement, clique sur **Chercher mes routeurs**, ajoute les tiens et connecte-toi. L'interface est en français ou en anglais, selon Windows ou ton choix dans Paramètres.

Au lancement, l'application regarde s'il y a une nouvelle version, la télécharge et vérifie son empreinte. Rien ne s'installe sans clic, et tes données sont gardées.

MSI sans fenêtre : `msiexec /i fichier.msi /qn ALLUSERS=1` pour tout le PC (console administrateur), `ALLUSERS=2 MSIINSTALLPERUSER=1` pour l'utilisateur.

## Données

Rien n'est envoyé ailleurs qu'à tes routeurs, sauf la recherche de mise à jour sur GitHub, qui se coupe dans Paramètres.

- Réglages, dernières lectures, journal et analyses : `%LOCALAPPDATA%\ControleReseau\`
- Mots de passe des routeurs : Gestionnaire d'identification de Windows (service « ControleReseau »)
- Clés Wi-Fi : jamais enregistrées par l'application. Un fichier de connexion partagé est effacé à la fermeture, une image enregistrée dans Téléchargements y reste.

## Analyse avec Nmap

La page « Analyser » cherche les ports ouverts d'un appareil avec [Nmap](https://nmap.org), créé par Gordon « Fyodor » Lyon et développé par le projet Nmap. Il faut l'installer soi-même : il n'est ni fourni ni téléchargé par ce projet, et tout le reste marche sans lui. N'analyse que ton propre réseau : l'application n'accepte que des adresses de la maison.

## Compiler

```
cargo test
cargo build --release
./installateurs/construire.ps1
```

`construire.ps1` télécharge Inno Setup et WiX dans `target/outils` sans les installer, et demande .NET 6 ou plus récent. Une version compilée à la main ne cherche pas de mise à jour ; `GITHUB_REPOSITORY=propriétaire/projet` au moment de compiler l'active.

Essais sans toucher aux vraies données : variables `RESEAU_DOSSIER` (autre dossier) et `RESEAU_COFFRE` (autre coffre de mots de passe).

En console, lecture seule, mot de passe dans `RESEAU_MDP` : `gipdada-router --lire <livebox|openwrt|miwifi|freebox|sfr|upnp> <IP>`, et `gipdada-router --analyser <IP> [complet]`.

Publier une version : changer `version` dans `Cargo.toml`, lancer `cargo build`, écrire son passage dans `CHANGELOG.md`, puis envoyer l'étiquette `v` suivie du même numéro. GitHub compile, construit les installateurs et publie.

## Crédits

- **[Nmap](https://nmap.org)** : analyse des appareils. © Nmap Software LLC, sous [Nmap Public Source License](https://nmap.org/npsl/). Nmap est une marque de Nmap Software LLC. Ce projet lance le programme installé sur le PC ; il n'est ni lié à Nmap, ni approuvé par ses auteurs.
- **[Dashboard Icons](https://github.com/homarr-labs/dashboard-icons)** (Homarr Labs) : logos des marques, sous [Apache 2.0](ressources/routeurs/LICENSE).
- **[egui](https://github.com/emilk/egui)** : l'interface, et les autres bibliothèques Rust listées dans [Cargo.toml](Cargo.toml).
- **[Inno Setup](https://jrsoftware.org/isinfo.php)** et **[WiX](https://wixtoolset.org)** : les installateurs.

Livebox et Orange, Freebox et Free, SFR, Xiaomi, OpenWrt et les autres noms et logos appartiennent à leurs propriétaires. Ils servent seulement à reconnaître les routeurs. Ce projet n'est lié à aucune de ces marques.

## Licence

[MIT](LICENSE) pour le code de ce projet. Nmap et les logos gardent la leur.
