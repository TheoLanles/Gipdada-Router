# Gipdada-Router

<img src="ressources/icone.png" width="96" alt="Logo de Gipdada-Router">

🇫🇷 Français · 🇬🇧 [English](README.en.md)

**Application Windows de gestion de la Livebox et des autres routeurs domestiques, sans temps d'attente à l'écran.**

## Présentation

L'interface web de la Livebox 5 est lente : chaque réglage doit être validé par la box avant de pouvoir passer au suivant, ce qui impose une attente à chaque modification.

Gipdada-Router a été conçu pour répondre à ce problème :

- **Affichage immédiat.** La dernière lecture est affichée dès l'ouverture, pendant que l'application interroge la box en arrière-plan.
- **File d'attente.** Les modifications peuvent être enchaînées sans attendre : l'application les envoie une par une, dans l'ordre, et signale la fin de chacune.
- **Gestion indépendante.** Chaque routeur est traité séparément : un appareil lent ne bloque ni la fenêtre ni les autres.

Le temps nécessaire à la Livebox pour appliquer un réglage reste le même ; seule l'attente devant l'écran disparaît.

Le projet prend désormais en charge d'autres routeurs. La présence d'une Livebox n'est pas requise : une Bbox, une Freebox ou un routeur OpenWrt seul suffit. La liste complète figure dans [Routeurs compatibles](#routeurs-compatibles).

L'application est écrite en [Rust](https://www.rust-lang.org/fr) : un programme natif et léger, sans navigateur intégré.

## Interface

L'application reprend le style de l'interface de Windows 11 : effets Mica et Mica Alt, icônes et polices du système, couleur d'accentuation de Windows, thèmes clair et sombre. Un fond uni sans transparence est également proposé ; il est utilisé d'office si les effets de transparence sont désactivés dans Windows. L'interface est disponible en français et en anglais.

Les captures ci-dessous présentent un réseau fictif.

**Accueil**

L'état d'Internet, les chiffres utiles et ce qui demande une action, sans ouvrir les pages des routeurs.

![Page d'accueil](docs/accueil-fr.png)

**Cartographie du réseau**

![Cartographie du réseau](docs/carte-fr.png)

**Wi-Fi : QR code, mot de passe, réseau invité, bandes et canaux**

![Page Wi-Fi](docs/wifi-fr.png)

**Ports ouverts depuis Internet**

![Configuration des ports](docs/ports-fr.png)

**Résumé d'un routeur : chiffres clés, mise à jour et débit des ports Ethernet**

![Résumé d'un routeur](docs/resume-fr.png)

**Ports d'un switch 3Com : état, VLAN, trafic et réglages**

![Ports d'un switch](docs/switch-fr.png)

**Journal des appels de la Livebox**

![Journal des appels](docs/telephone-fr.png)

## Routeurs compatibles

✅ oui · ❌ non · ➖ sans objet

|  | Livebox | Bbox | Freebox | Box SFR | OpenWrt, routeur principal | OpenWrt, point d'accès | Ubiquiti UniFi | ASUS | Xiaomi MiWiFi | FRITZ!Box | MikroTik | Autres, par UPnP | Switchs gérés, par SNMP |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: |
| État et informations | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ ¹ | ✅ |
| Appareils connectés, carte | ✅ | ✅ | ✅ | ✅ ² | ✅ | ✅ ² | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ |
| Renommer un appareil sur le routeur ³ | ✅ | ❌ | ✅ | ❌ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ |
| Bloquer Internet pour un appareil | ✅ | ❌ | ✅ | ❌ | ✅ | ➖ | ✅ | ✅ | Wi-Fi seulement | ✅ | ✅ | ❌ | ❌ |
| Réveil à distance (Wake-on-LAN) | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ | ✅ | ✅ | ✅ ⁶ | ✅ | ✅ | ❌ | ❌ |
| Allumer ou éteindre le Wi-Fi | ✅ | ✅ | ✅ | ✅ | ✅ ⁴ | ✅ ⁴ | ✅ ⁴ | ✅ ⁴ | ✅ ⁴ | ✅ ⁴ | ✅ ⁴ | ❌ | ➖ |
| Wi-Fi invité | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ | ❌ | ❌ | ➖ |
| Changer de canal Wi-Fi | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ➖ |
| Changer le nom et le mot de passe du Wi-Fi | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ | ❌ | ❌ | ➖ |
| Cacher le nom du Wi-Fi | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ | ❌ | ❌ | ➖ |
| Sécurité du Wi-Fi (WPA2, WPA3) | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Associer un appareil par WPS | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Horaires du Wi-Fi | ✅ | ✅ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Durée du Wi-Fi invité | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Puissance et largeur du Wi-Fi | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ➖ |
| Réseaux Wi-Fi voisins | ❌ | ✅ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Éjecter un appareil du Wi-Fi | ❌ | ❌ | ❌ | ❌ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| QR code et mot de passe du Wi-Fi | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ | ➖ |
| Ouvrir et fermer des ports | ✅ | ✅ | ✅ | ❌ | ✅ | ➖ | ✅ | ✅ | ✅ ⁶ | ✅ | ✅ | ✅ | ➖ |
| Désactiver une règle sans la supprimer | ✅ | ✅ | ✅ | ❌ | ✅ | ➖ | ✅ | ❌ | ❌ | ✅ | ✅ | ❌ | ➖ |
| Modifier un port déjà ouvert | ✅ ¹¹ | ✅ ¹¹ | ✅ | ❌ | ✅ | ➖ | ✅ | ✅ ¹¹ | ✅ ¹¹ ⁶ | ✅ ¹¹ | ✅ | ✅ ¹¹ | ➖ |
| Ouvertures IPv6 | ✅ | ❌ | ❌ | ❌ | ❌ | ➖ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Niveau du pare-feu | ✅ | ❌ | ❌ | ❌ | ❌ | ➖ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Règles de pare-feu personnalisées | ✅ | ❌ | ❌ | ❌ | ✅ | ➖ | ❌ | ❌ | ❌ | ❌ | ✅ | ❌ | ➖ |
| Réponse au ping, DMZ | ✅ | ✅ | ✅ | ❌ | ✅ | ➖ | ❌ | ✅ | DMZ ⁶ | ❌ | ✅ | ❌ | ➖ |
| Activer ou couper l'UPnP | ✅ | ✅ | ✅ | ❌ | ✅ ⁵ | ➖ | ❌ | ✅ | ✅ ⁶ | ❌ | ✅ | ❌ | ➖ |
| Adresses réservées (DHCP) | ✅ | ✅ | ✅ | ❌ | ✅ | ➖ | ✅ | ✅ | ✅ ⁶ | ❌ | ✅ | ❌ | ➖ |
| Plage d'adresses distribuées | ✅ | ✅ | ✅ | ❌ | ✅ | ➖ | ❌ | ❌ | ✅ ⁶ | ❌ | ❌ | ❌ | ➖ |
| DynDNS | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Sauvegarde, historique des redémarrages | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| Normes Wi-Fi acceptées | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ ⁷ | ✅ | ✅ | ❌ | ➖ |
| Ports Ethernet : vitesse, débit en direct | ✅ | ❌ | ✅ | ❌ | ✅ | ✅ | ✅ | ❌ | branché ou non | ✅ ⁸ | ✅ | ❌ | ✅ |
| Journal des appels (lecture seule) | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Nom du routeur | ❌ | ❌ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ |
| Mise à jour du routeur : recherche, installation | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ |
| Sauvegarde des réglages sur le PC | ❌ | ❌ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ |
| Décodeurs TV : liaison, signal, état | ✅ | ✅ ¹⁰ | ✅ | ✅ ¹⁰ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ➖ |
| Répéteurs Wi-Fi et leurs appareils | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ➖ |
| Services, journal du routeur, fuseau horaire | ❌ | ❌ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | fuseau horaire | ❌ | ❌ | ❌ | ❌ |
| Voyants | ✅ ¹² | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ |
| Ports d'un switch : marche, nom, vitesse, VLAN | ➖ | ➖ | ➖ | ➖ | ➖ | ➖ | ➖ | ➖ | ➖ | ➖ | ➖ | ➖ | 3Com |
| Redémarrer | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | 3Com |
| **Testé sur un appareil réel** | Livebox 5 | lecture de l'API seulement ⁹ | ❌ | ❌ | ❌ | Xiaomi AX3000T | ❌ | ❌ | Mi Router 4A | ❌ | ❌ | lecture seulement | Switch 3Com, en lecture |

1. État de la connexion et adresse IP publique seulement.
2. Appareils en Wi-Fi sur ce routeur seulement.
3. Quand le routeur ne sait pas garder un nom, l'application peut le conserver sur le PC.
4. Bande par bande ; sur UniFi, réseau par réseau.
5. Si le paquet `miniupnpd` est installé.
6. Quand le routeur Xiaomi est le routeur principal, pas en point d'accès.
7. Selon les modèles.
8. Toutes les prises comptées ensemble.
9. Formats relevés sur une Bbox Wi-Fi 7 (F@st5696b). Les réglages n'ont pas encore été essayés sur une vraie box.
10. Reconnus d'après leur type ou leur nom ; la box ne dit pas s'ils sont en marche ou en veille.
11. L'ancienne règle est supprimée puis recréée avec les changements ; en cas d'échec, l'ancienne est remise.
12. Livebox 6 et 7 seulement.

**Switchs gérés (HP, Dell, 3Com, Cisco…)** : l'application les trouve sur le réseau et affiche leurs ports, leur vitesse, leur trafic, leurs erreurs et les appareils branchés sur chaque port. Le SNMP (v1 ou v2c) doit être activé en lecture sur le switch. Avec le compte d'un switch 3Com, elle peut aussi allumer ou éteindre un port, changer son nom, sa vitesse et son VLAN, et redémarrer le switch. Elle passe par SSH, ou par Telnet (non chiffré) si SSH n'est pas disponible. Les autres marques sont seulement lues. Essayé en vrai sur un switch 3Com, en lecture ; les modifications n'ont été essayées que sur un switch simulé.

**Limites connues**

- Sur les appareils réels, la lecture et le changement de nom sont les fonctions principalement vérifiées. La prise en charge de la Bbox, de la Freebox, des box SFR, d'OpenWrt en routeur principal et des routeurs Ubiquiti UniFi, ASUS, FRITZ!Box et MikroTik repose sur leur documentation et n'a été testée qu'avec des routeurs simulés (pour la Bbox, à partir de réponses relevées sur une vraie box). Les retours sur des modèles réels sont bienvenus dans les [Issues](../../issues).
- « Autres » : TP-Link, Netgear et toute box dont l'UPnP est activé.
- Un routeur dont la page ne répond qu'en HTTPS n'est pas encore reconnu, sauf la Bbox et les consoles UniFi.
- Bbox : la connexion se fait en HTTPS, avec vérification du certificat ; un ancien modèle qui ne répondrait qu'en HTTP n'est pas géré. Le blocage d'Internet n'est pas proposé, car la box l'applique par un planning commun à plusieurs appareils. Un nouveau nom est conservé sur le PC, car l'enregistrer sur la box fixerait aussi l'adresse IP de l'appareil. Les répéteurs Wi-Fi apparaissent sur la carte avec leurs appareils, en lecture seule.
- Ubiquiti : consoles UniFi, UniFi OS Server (port 11443) et contrôleur seul (port 8443), avec un compte administrateur local sans double vérification. EdgeRouter et airMAX ne sont pas pris en charge. Le certificat de la console n'est pas vérifié, car elle le signe elle-même.
- Téléphone : l'application affiche seulement le journal des appels et l'état de la ligne. Elle ne contient aucune commande pour appeler, faire sonner ou effacer un appel.
- Décodeurs TV et répéteurs : en lecture seule. L'application n'envoie aucune touche de télécommande et ne réveille pas un décodeur en veille. Seule la reconnaissance d'un décodeur Orange par une Livebox 5 a été vérifiée sur du matériel réel ; les répéteurs des autres marques n'ont été essayés que sur des routeurs simulés.
- Mise à jour du routeur : la date et la recherche ont été lues sur du matériel réel, mais l'installation n'a été essayée que sur des routeurs simulés. La Livebox ne sait pas chercher sans installer. Sur OpenWrt, le nouveau logiciel est préparé par le service officiel d'OpenWrt avec les paquets déjà installés, puis son empreinte est vérifiée avant l'installation.
- L'application demande une confirmation avant toute action entraînant une coupure.

## Installation

Deux installateurs sont disponibles dans les [versions publiées](../../releases/latest), pour Windows 10 et 11 en 64 bits :

- `…-setup.exe` : installateur classique, pour les PC x64 et ARM64 (la bonne version est choisie automatiquement)
- `…-x64.msi` : format Windows Installer, version x64 seulement ; sur un PC ARM sous Windows 11, elle fonctionne par émulation

L'installation peut concerner tout le PC (par défaut, avec un compte administrateur) ou uniquement l'utilisateur actuel. Les fichiers n'étant pas signés, Windows SmartScreen peut afficher un avertissement : sélectionner « Informations complémentaires », puis « Exécuter quand même ».

Au premier lancement, le bouton **Chercher mes routeurs** détecte les appareils du réseau. Il reste à ajouter les routeurs souhaités et à saisir leurs identifiants. La langue suit celle de Windows et peut être modifiée dans les paramètres.

L'application recherche une nouvelle version au démarrage puis toutes les 6 heures, la télécharge en arrière-plan et compare son empreinte à celle de GitHub et à celle du fichier `SHA256SUMS.txt`. Les données sont toujours conservées. L'installation dépend du choix fait au départ :

- **pour l'utilisateur actuel** : la mise à jour s'installe seule à la fermeture de l'application, ou immédiatement avec le bouton affiché à gauche ;
- **pour tout le PC** : le bouton lance l'installation, car Windows demande l'accord d'un administrateur.

Les mises à jour automatiques peuvent être désactivées dans les paramètres.

Chaque version publiée contient un fichier `SHA256SUMS.txt`. Pour vérifier un installateur téléchargé : `Get-FileHash fichier.exe` dans PowerShell, puis comparer le résultat.

Installation silencieuse du MSI : `msiexec /i fichier.msi /qn ALLUSERS=1` pour tout le PC (console administrateur), `ALLUSERS=2 MSIINSTALLPERUSER=1` pour l'utilisateur.

## Données et confidentialité

L'application communique uniquement avec les routeurs et les appareils du réseau local, à l'exception de la recherche de mises à jour sur GitHub, qui peut être désactivée dans les paramètres.

- Réglages, dernières lectures, journal et analyses : `%LOCALAPPDATA%\ControleReseau\`
- Mots de passe des routeurs : Gestionnaire d'identification de Windows (service « ControleReseau »)
- Clés SSH des switchs 3Com déjà vus : `ssh_connus`, dans le premier dossier ci-dessus. Si une clé change, rien n'est envoyé au switch
- Journal des appels : affiché seulement, jamais enregistré sur le PC.
- Clés Wi-Fi : jamais enregistrées par l'application. Une image enregistrée dans Téléchargements y reste.

## Analyse avec Nmap

La page « Analyser » cherche les ports ouverts d'un appareil avec [Nmap](https://nmap.org), créé par Gordon « Fyodor » Lyon et développé par le projet Nmap. Nmap doit être installé séparément : il n'est ni fourni ni téléchargé par ce projet, et les autres fonctions restent disponibles sans lui. L'analyse doit se limiter à son propre réseau ; l'application n'accepte que des adresses locales.

## Compilation

```
cargo test
cargo build --release
./installateurs/construire.ps1
```

`construire.ps1` télécharge Inno Setup et WiX dans `target/outils` sans les installer, et demande .NET 6 ou plus récent. Pour ajouter la version ARM64 : `cargo build --release --target aarch64-pc-windows-msvc`, puis `construire.ps1 -ExeArm` suivi du chemin de l'exécutable obtenu. Les mises à jour viennent de ce dépôt ; `GITHUB_REPOSITORY=propriétaire/projet` au moment de compiler en choisit un autre, une valeur vide les désactive.

Essais sans toucher aux vraies données : variables `RESEAU_DOSSIER` (autre dossier) et `RESEAU_COFFRE` (autre coffre de mots de passe).

En console, lecture seule, mot de passe dans `RESEAU_MDP` : `gipdada-router --lire <livebox|openwrt|miwifi|freebox|sfr|asus|bbox|fritz|mikrotik|unifi|upnp|switch> <IP>`, et `gipdada-router --analyser <IP> [complet]`.

Publication d'une version : modifier `version` dans `Cargo.toml`, lancer `cargo build`, écrire son passage dans `CHANGELOG.md`, puis pousser l'étiquette `v` suivie du même numéro. GitHub compile, construit les installateurs et publie.

## Contributions

Les retours et les corrections sont bienvenus dans les [Issues](../../issues) et les [Pull requests](../../pulls), en particulier pour les routeurs qui n'ont pas encore été testés sur un appareil réel. Un relevé des réponses du routeur, sans mot de passe, clé Wi-Fi ni adresse personnelle, aide beaucoup.

- **[TheoLanles](https://github.com/TheoLanles)** : prise en charge de la Bbox et de ses répéteurs, d'après une Bbox Wi-Fi 7, et d'UniFi OS Server.

## Crédits

- **[Nmap](https://nmap.org)** : analyse des appareils. © Nmap Software LLC, sous [Nmap Public Source License](https://nmap.org/npsl/). Nmap est une marque de Nmap Software LLC. Ce projet lance le programme installé sur le PC ; il n'est ni lié à Nmap, ni approuvé par ses auteurs.
- **[Dashboard Icons](https://github.com/homarr-labs/dashboard-icons)** (Homarr Labs) : logos des marques, sous [Apache 2.0](ressources/routeurs/LICENSE).
- **[egui](https://github.com/emilk/egui)** : l'interface, et les autres bibliothèques Rust listées dans [Cargo.toml](Cargo.toml).
- **[Inno Setup](https://jrsoftware.org/isinfo.php)** et **[WiX](https://wixtoolset.org)** : les installateurs.

Livebox et Orange, Bbox et Bouygues Telecom, Freebox et Free, SFR, OpenWrt, Ubiquiti UniFi, ASUS, Xiaomi, FRITZ!Box, MikroTik et les autres noms et logos appartiennent à leurs propriétaires. Ils servent seulement à reconnaître les routeurs. Ce projet n'est lié à aucune de ces marques.

## Licence

[MIT](LICENSE) pour le code de ce projet. Nmap et les logos gardent la leur.
