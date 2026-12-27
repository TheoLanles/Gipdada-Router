# Changelog

## Non publié

- Bbox : le logo Bouygues Telecom remplace l'icône générique.
- Copier une adresse, un nom ou un mot de passe affiche « Copié » en bas à droite de la fenêtre, et non plus à côté du texte. Le bouton « Copier » du journal le confirme aussi.
- Accueil et Résumé : l'adresse IP publique, les autres adresses (DNS, passerelle, MAC), le modèle et le numéro de série se copient d'un clic. Un clic lent sur l'IP publique marche aussi.
- Animations et défilement plus fluides : l'application suit la fréquence de l'écran. Sur un écran à 165 Hz, elle restait entre 80 et 100 images par seconde.
- Pages Appareils et Cartographie plus légères, et démarrage un peu plus rapide.

## 0.8.1

- Nouveau logo dans le style de Windows 11 : une box et ses ondes Wi-Fi, dans l'application et les installateurs.
- Un nouveau logo apparaît aussi sur l'app épinglée à la barre des tâches ou au menu Démarrer.
- Corrigé : en changeant d'onglet ou de page, les coins arrondis de la page et des cartes devenaient carrés un court instant.
- Découverte : seuls les appareils qui gèrent la connexion Internet sont proposés par UPnP. Les ponts Philips Hue n'apparaissent plus.
- Bbox : l'adresse « 0.0.0.0 » n'est plus affichée, ni les appareils hors ligne sans nom ni adresse.
- Résumé : « Ouvrir un port » a l'icône des ports, et non plus celle du pare-feu.
- UniFi : un switch ou une borne déjà réglé par une console ajoutée n'est plus proposé à part dans la découverte.
- UniFi : durée d'allumage affichée aussi pour une console sans passerelle UniFi.
- F5 relit tous les routeurs connectés, avec l'avancement en bas de la page.

## 0.8.0

- Nouvel accueil : état d'Internet et débit en direct, appareils, Wi-Fi (invité et QR code), ports ouverts, pare-feu, et une partie « À savoir » (nouvel appareil, mise à jour, mot de passe attendu, horloge fausse, Wi-Fi sans mot de passe…).
- Pages des routeurs réorganisées : chiffres clés et raccourcis dans le résumé, réglages regroupés par sujet, une ligne et une icône par réglage. Les actions d'un appareil sont dans son menu « … ».
- Appareils et ports : plus de barre de défilement horizontale quand tout tient. Chaque colonne suit la taille de son contenu ; une IPv6 n'est coupée que si la place manque.
- Nouvel appareil : « Voir » ouvre la liste avec un contour autour de lui, même s'il est hors ligne. Le contour part au clic suivant.
- Pare-feu : règles personnalisées sur Livebox (IPv4 et IPv6), OpenWrt et MikroTik. L'application les liste, en ajoute, les désactive et les supprime. Sur la Livebox, le niveau « Personnalisé » se choisit aussi, avec un avertissement : la box ne suit ces règles qu'à ce niveau.
- Appareils : au survol, le cadenas rouge dit ce que le blocage coupe (Internet ou le Wi-Fi de la borne).
- Une icône devant chaque onglet d'un routeur.
- Animations : une page arrive du bas ou du haut selon sa place dans le menu, et de la droite ou de la gauche selon l'onglet.
- Couleurs : l'application reprend toujours la couleur d'accentuation de Windows, éclaircie ou assombrie si besoin pour rester lisible, et la suit quand elle change. Avant, une couleur trop sombre était remplacée par du bleu.
- Boutons sélectionnés et listes déroulantes dans le style de Windows 11.
- Fond de la fenêtre : si les effets de transparence sont désactivés dans Windows, l'application passe en fond simple et le réglage est grisé. Le choix revient quand ils sont réactivés.
- Switchs 3Com : avec le compte du switch, l'application allume ou éteint un port, change son nom, sa vitesse et son VLAN, et redémarre le switch. Elle essaie SSH, puis Telnet. Le port par lequel passe le PC est protégé.
- Accueil : les cartes du haut suivent la vraie box Internet, reconnue par la route de sortie du PC. Sans elle, elles montrent ce que savent les autres routeurs.
- Corrigé : une lecture coupée en route n'efface plus la liste des appareils déjà connus.
- Corrigé : cartographie sans la box. Un autre routeur ne prend plus sa place : chacun reste sur sa branche, d'après la box, les switchs et les adresses connues du PC. Une box pas ajoutée est quand même dessinée.
- Corrigé : la bulle « Copié » s'affiche à droite du texte copié, avec une pointe vers lui, et non plus au bout de la carte.
- Corrigé : au lancement, le fond Mica ou Mica Alt restait parfois une couleur unie.

## 0.7.0

- Livebox : mise à jour de la box (version, date de la dernière mise à jour, recherche et installation), sécurité, puissance et largeur du Wi-Fi, association WPS, nom et mot de passe du Wi-Fi invité, ouvertures IPv6, sauvegarde automatique et restauration, voyants et écran des Livebox 6 et 7.
- OpenWrt : recherche et installation des mises à jour avec les paquets déjà présents, sauvegarde sur le PC, sécurité, isolation et itinérance du Wi-Fi, serveurs DNS, accélération, heure par Internet.
- Xiaomi : recherche et installation des mises à jour, sauvegarde et journal sur le PC, blocage d'un appareil en Wi-Fi, plage d'adresses, pays du Wi-Fi, partage du débit, fuseau horaire, état des prises.
- Résumé : nouvelle partie « Toutes les informations » avec tout ce que le routeur sait dire de lui.
- Switchs gérés (HP, Dell, 3Com, Cisco…) : trouvés sur le réseau et lus par SNMP, avec les ports, le trafic, les erreurs et les appareils de chaque port. Lecture seule.
- Ports : bouton « Modifier ». Freebox, OpenWrt, MikroTik et UniFi modifient la règle ; les autres la suppriment puis la recréent, et l'ancienne est remise en cas d'échec.
- Ports : la modification se fait directement sur la ligne du port.
- Wi-Fi invité : mot de passe et QR code, comme pour le Wi-Fi normal, même quand il est éteint.
- Wi-Fi : le partage par la fenêtre de Windows est retiré. Il reste le QR code et un bouton pour copier le mot de passe.
- Cartographie : un menu choisit les routeurs et les switchs affichés. Un switch ne montre plus que les appareils branchés derrière lui, et les bornes reliées à lui s'accrochent à son port.
- Répéteurs : seuls ceux de la même marque que le routeur principal sont montrés comme ses répéteurs.
- Adresses réservées : la barre de défilement horizontale n'apparaît plus quand la fenêtre est assez grande.
- Les installations de mise à jour et les nouveaux réglages n'ont été essayés que sur des routeurs simulés.
- Bbox, contribution de [TheoLanles](https://github.com/TheoLanles) ([#7](https://github.com/stevSTANY/Gipdada-Router/pull/7)) : journal des appels en lecture seule, DynDNS, horaires de coupure du Wi-Fi et réseaux Wi-Fi voisins.
- Bbox : après un changement de port, de pare-feu ou d'adresse réservée, seule la partie concernée est relue.

## 0.6.9

- Textes de l'application plus courts et plus clairs, en français et en anglais, contribution de [TheoLanles](https://github.com/TheoLanles) ([#5](https://github.com/stevSTANY/Gipdada-Router/pull/5)).
- Résumé d'un routeur : nouvelle liste des décodeurs TV et des répéteurs Wi-Fi, avec la liaison, le signal et l'état. La fiche ajoute le modèle et la norme Wi-Fi quand le routeur les donne. Lecture seule : aucune touche n'est envoyée au décodeur, et un décodeur en veille n'est pas réveillé.
- Décodeurs TV : Livebox et Freebox (en marche ou en veille), Bbox et box SFR (d'après leur type ou leur nom).
- Répéteurs et bornes Wi-Fi : Livebox, Freebox, FRITZ!Box, ASUS AiMesh, Xiaomi et UniFi, en plus de la Bbox. La carte du réseau place sous chacun les appareils qui passent par lui. Essayé sur des routeurs simulés seulement, sauf le décodeur de la Livebox.
- Box SFR : les appareils branchés par câble et les noms apparaissent, quand la box les donne.
- Mises à jour : le fichier `SHA256SUMS.txt` est aussi téléchargé, et son empreinte doit être celle de l'installateur, sinon rien n'est installé.

## 0.6.8

- Ubiquiti, contribution de [TheoLanles](https://github.com/TheoLanles) ([#3](https://github.com/stevSTANY/Gipdada-Router/pull/3)) : UniFi OS Server, installé sur un PC ou un serveur (port 11443), est reconnu. La recherche trouve aussi un contrôleur sans page sur le port 80. La connexion avec un compte n'a pas encore été essayée sur ce serveur.
- Bbox, contribution de [TheoLanles](https://github.com/TheoLanles) ([#4](https://github.com/stevSTANY/Gipdada-Router/pull/4)) : répéteurs Wi-Fi. La carte du réseau les montre avec les appareils qui passent par eux ; la fiche d'un appareil donne le répéteur, le vrai signal, la norme et le débit de la liaison.

## 0.6.7

- Mises à jour : elles se téléchargent en arrière-plan. Quand l'application est installée pour l'utilisateur seulement, elles s'installent ensuite toutes seules à sa fermeture. Quand elle est installée pour tout le PC, Windows exige un accord : le bouton à gauche lance l'installation.
- Mises à jour : la recherche est refaite toutes les 6 heures quand l'application reste ouverte, et plus tôt après un échec.
- Corrigé : une version compilée à la main ne cherchait jamais de mise à jour.
- Versions publiées : le fichier `SHA256SUMS.txt` donne l'empreinte de chaque installateur.
- Bbox, contribution de [TheoLanles](https://github.com/TheoLanles) ([#2](https://github.com/stevSTANY/Gipdada-Router/pull/2)) : nom, mot de passe et visibilité du Wi-Fi, avec les commandes de la page web de la box. Pas encore essayé sur une vraie box.
- Bbox : l'interrupteur par bande disparaît. La box n'a pas de commande pour éteindre une seule bande ; l'interrupteur général reste.
- Bbox : seuls les canaux et largeurs proposés par la page de la box sont offerts.

## 0.6.6

- Bbox, contribution de [TheoLanles](https://github.com/TheoLanles) ([#1](https://github.com/stevSTANY/Gipdada-Router/pull/1)) : prise en charge refaite à partir de réponses relevées sur une vraie Bbox Wi-Fi 7. La connexion passe en HTTPS et marche aussi quand le PC n'utilise pas le DNS de la box.
- Bbox, nouvelles fonctions : Wi-Fi invité, canal, désactiver une règle de port sans la supprimer, ping, DMZ, UPnP, adresses réservées et plage distribuée, oubli d'un appareil hors ligne, normes Wi-Fi, débit max, état de la fibre et fiche des appareils. Les réglages n'ont pas encore été essayés sur une vraie box.
- Page Découverte : la liste des routeurs réglables est à jour.

## 0.6.5

- Animations : la barre de couleur glisse d'un onglet à l'autre, dans le menu de gauche et en haut d'un routeur, et les pages apparaissent en douceur.
- Livebox, Wi-Fi : changer le nom et le mot de passe, cacher le nom, horaires de coupure, durée du Wi-Fi invité.
- Livebox, nouvel onglet Système : sauvegarde des réglages chez Orange, DynDNS, derniers redémarrages avec leur raison. Aussi : plage d'adresses distribuées, signal de la fibre, oubli d'un appareil hors ligne.
- Nouveaux routeurs : ASUS, Bbox, FRITZ!Box et MikroTik (essayés sur des routeurs simulés seulement).
- Freebox et OpenWrt : nom et mot de passe du Wi-Fi, nom caché, plage d'adresses. Xiaomi : allumer ou éteindre une bande, canal, nom et mot de passe.
- Windows ARM64 : version native, dans le même installateur .exe que la version x64.
- Résumé d'un routeur : normes Wi-Fi acceptées (Wi-Fi 4 à 7), et ports Ethernet avec leur vitesse, leur débit max et ce qu'ils reçoivent et envoient en direct. Livebox : aussi les serveurs DNS, le préfixe IPv6 et l'état de la télévision.
- Livebox et Freebox, nouvel onglet Téléphone : derniers appels (manqués, reçus, passés) avec les noms du carnet de la box, et état de la ligne sur Livebox. Lecture seule, rien n'est enregistré sur le PC.
- Ubiquiti UniFi : appareils, réseaux Wi-Fi, ports, adresses réservées, blocage (essayé sur une console simulée seulement).
- OpenWrt : horaires du Wi-Fi, puissance et largeur, réseaux voisins, éjecter ou refuser un appareil, services, journal, nom, fuseau horaire, relance de la connexion Internet.
- Xiaomi : nom caché, puissance, largeur, voyants, nom du routeur, mise à jour disponible. En routeur principal : ports, DMZ, UPnP, adresses réservées, réveil à distance.
- Listes des appareils, des ports et des adresses réservées : elles prennent toute la largeur de la fenêtre.
- Corrigé : la barre de couleur du menu ne glissait pas quand on remontait vers le haut.

## 0.6.0

- Application en français ou en anglais : selon la langue de Windows, ou au choix dans Paramètres. L'installateur .exe aussi.

## 0.5.4

- Carte d'un routeur principal : les routeurs secondaires reliés à lui y sont aussi, avec le nombre de leurs appareils. Un clic ouvre leur propre carte.

## 0.5.3

- Ordre des routeurs au choix : garde le clic gauche appuyé sur un routeur et déplace-le, dans le menu ou sur l'accueil. L'ordre est le même aux deux endroits.
- Logo de la marque de chaque routeur (Orange, Free, OpenWrt, Xiaomi, TP-Link…), dans le menu, l'accueil, la découverte et la carte. Icône neutre pour les autres.
- Aucune marque n'est obligatoire : une OpenWrt ou une Freebox seule remplit l'accueil, la carte et les appareils comme une Livebox.
- OpenWrt : marche aussi sans Wi-Fi (mini PC), avec le 6 GHz, et avec les versions d'avant la 21.
- Découverte : essaie d'abord le routeur par défaut, puis toutes les cartes réseau du PC (VPN, machines virtuelles, deuxième réseau), et les réseaux plus grands que 254 adresses.
- Livebox : les autres modèles que la 5 n'ont pas les mêmes noms d'interfaces, l'application s'y adapte.
- Fonctionne sur un PC neuf sans installer de composant Microsoft en plus. Si la fenêtre ne peut pas s'ouvrir, un message le dit.

## 0.5.2

- Cartographie générale : un routeur secondaire est accroché à la prise de la box où il est branché, avec ses propres appareils. Un routeur d'un autre réseau reste à part.
- Page d'un routeur : la carte est dans l'onglet Appareils, avec un bouton pour passer de la liste à la carte.
- Fond de la fenêtre : Mica, Mica Alt ou Simple (sans transparence). Acrylique est retiré.

## 0.5.1

- Thème clair complet : l'application suit le mode de Windows, ou reste en clair ou en sombre (Paramètres).
- Fond de la fenêtre au choix : Mica, Mica Alt (par défaut) ou Acrylique.
- Le bouton de mise à jour dit ce qu'il fait, avec l'icône de Windows Update : pastille jaune pour une petite version, rouge pour une grosse.
- Accueil : cliquer sur un routeur ouvre sa page.
- Logo redessiné d'après le premier.

## 0.5.0

### Nouveau
- Cartographie : qui est relié à quel routeur, pour toute la maison (menu de gauche) ou pour un seul routeur (onglet à côté d'Appareils).
- Wi-Fi : QR code pour rejoindre le réseau, et partage de la connexion par la fenêtre de partage de Windows (nom et mot de passe, ou fichier de connexion automatique pour iPhone, iPad et Mac).
- Mise à jour automatique : la nouvelle version se télécharge en arrière-plan, un bouton redémarre l'application pour l'installer. À couper dans Paramètres.
- Installateurs EXE et MSI (Windows 64 bits), pour tout le PC ou seulement pour l'utilisateur.
- Nouveau logo, et l'application s'appelle maintenant « Gipdada-Router ».

### Changé
- L'actualisation automatique d'un routeur déjà connecté ne s'affiche plus en bas, sauf si elle échoue.
- À la sortie de veille du PC, les routeurs sont relus ou reconnectés tout seuls.
- Renommer un appareil demande sur quels routeurs le faire, celui de la page étant coché. Un routeur qui ne sait pas garder un nom l'a dans l'application.
- L'analyse signale un appareil que la box croit hors ligne alors qu'il répond.

### Corrigé
- Un appareil renommé depuis la page d'un autre routeur l'était sur la box.
- Le résultat de la dernière modification réapparaissait à la lecture suivante.
- Une réponse vide de la Livebox passait pour un mot de passe refusé, et l'effaçait.

## 0.4.1
- Textes, champs et boutons alignés partout. Le menu « … » reste ouvert pendant qu'on écrit.

## 0.4.0
- Freebox, box SFR, OpenWrt en routeur principal, et toute autre box par UPnP (ports seulement).
- Nom d'utilisateur modifiable. Une adresse cliquée est copiée.

## 0.3.0
- Journal, paramètres, analyse des appareils avec nmap.
