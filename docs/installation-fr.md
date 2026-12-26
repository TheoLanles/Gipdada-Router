[← Retour au README](../README.md)

# Installation et données

## Installation

Deux installateurs sont disponibles dans les [versions publiées](../../../releases/latest), pour Windows 10 et 11 en 64 bits :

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
