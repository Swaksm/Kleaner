<img src="docs/logo.svg" alt="Kleaner" width="96">

# Kleaner : nettoyeur Windows gratuit et open source

[English](README.md) · **Français**

[![Release](https://img.shields.io/github/v/release/Swaksm/Kleaner?include_prereleases&label=release)](https://github.com/Swaksm/Kleaner/releases) [![License: MIT](https://img.shields.io/github/license/Swaksm/Kleaner)](LICENSE) [![Downloads](https://img.shields.io/github/downloads/Swaksm/Kleaner/total)](https://github.com/Swaksm/Kleaner/releases)

**Kleaner est un nettoyeur de disque gratuit et open source pour Windows 10 et 11, qui te dit ce que tu peux supprimer, et ce qui casse si tu le fais.**

**[Télécharger Kleaner pour Windows 10 et 11](https://swaks.org/fr/kleaner/)** (installateur ou version portable, gratuit).

![Kleaner en 30 secondes : analyse, un verdict sur chaque gros fichier, un nettoyage sans risque](docs/img/demo.gif)

Il libère de l'espace disque sans deviner : Kleaner analyse tes disques, explique ce qui prend la place, et nettoie ce qui est sans risque : caches, fichiers temporaires, restes de programmes désinstallés, vieux dossiers de projets. Tu restes connecté partout et tu ne perds ni fichier ni réglage.

| | |
|---|---|
| **Prix** | Gratuit, sans version payante, sans pub, sans compte |
| **Licence** | MIT, tout le code source est dans ce dépôt |
| **Systèmes** | Windows 10 et 11, 64 bits |
| **Format** | Exe portable (rien à installer) ou installateur |
| **Vie privée** | Aucune télémétrie ; en ligne seulement pour la vérification de mise à jour facultative ou sur clic |
| **Langues** | Français, anglais, espagnol, allemand, italien, portugais, russe, chinois |
| **Technologies** | Rust (Tauri 2), React, TypeScript |

[Télécharger](#télécharger) · [Ce que fait Kleaner](#ce-que-fait-kleaner) · [Comparatif](#kleaner-ccleaner-bleachbit-ou-assistant-de-stockage-) · [Questions fréquentes](#questions-fréquentes) · [Documentation](https://swaks.org/fr/kleaner/docs/)

## Pourquoi Kleaner

- **Il explique.** Chaque gros fichier et dossier a un verdict (supprimable, à nettoyer avec son outil, à désinstaller, casse quelque chose, tes fichiers, système, inconnu) avec ce que c'est, ce qui se passe si tu le supprimes et comment libérer la place proprement. 125 règles écrites à la main dans [`knowledge.json`](src-tauri/knowledge.json) ; sans règle, le verdict est « inconnu » : Kleaner ne devine jamais.
- **Il est prudent.** Tes fichiers vont seulement à la Corbeille, et le Journal peut les restaurer. La suppression définitive se limite à une liste publique de caches ([`cleaners.json`](src-tauri/cleaners.json) et le catalogue communautaire filtré [`winapp2.json`](src-tauri/winapp2.json)) et aux dossiers de projets recréables, vérifiée en Rust ([`guard.rs`](src-tauri/src/guard.rs)) et couverte par des tests. Rien n'est coché d'avance, et « Voir la liste exacte » montre chaque fichier avant toute suppression.
- **Il est discret.** Aucune télémétrie, aucun compte. Kleaner ne va en ligne que pour une vérification de mise à jour facultative (désactivée par défaut), ou quand tu cliques : Windows Update, winget, installation d'une mise à jour. Il ne touche jamais à tes mots de passe, cookies, sessions ou historique.
- **Il connaît les PC de développeurs, de joueurs et d'IA.** `node_modules`, `.venv`, `target`, `.gradle` des projets pas touchés depuis des mois (avec la commande qui les recrée), disques Docker et WSL, émulateurs Android, modèles Ollama, LM Studio et Hugging Face, caches PyTorch et conda, launchers de jeux (Steam, Epic, Riot, EA, Ubisoft, GOG, Battle.net) et instances de modpacks Minecraft. Sur le PC de l'auteur : 25 Go de vieux projets et 8 Go laissés par un Arduino désinstallé.

<p>
  <img src="docs/img/home.png" alt="Accueil : tes disques et ce que tu peux libérer" width="49%"> <img src="docs/img/cleanup.png" alt="Nettoyage : rien n'est coché d'avance" width="49%">
  <img src="docs/img/verdicts.png" alt="Fichiers : les plus gros, chacun avec son verdict" width="49%"> <img src="docs/img/programs.png" alt="Programmes : taille réelle, dernier lancement, restes" width="49%">
  <img src="docs/img/automation.png" alt="Automatisation : tes tâches de nettoyage et des modèles" width="49%"> <img src="docs/img/health.png" alt="Santé et sécurité : un bilan en lecture seule" width="49%">
</p>

## Ce que fait Kleaner

- **Analyse** les disques que tu choisis : espace libre, plus gros fichiers et dossiers, répartition par type, carte du disque. Tri par taille, nom ou date, filtres par nom, verdict ou ancienneté. En mode administrateur sur NTFS, Kleaner lit directement la table des fichiers (en lecture seule) : environ 4 à 10 fois plus vite (2 s au lieu de 8 à 21 s sur un disque système de 420 Go).
- **Nettoyage** : 46 éléments intégrés et environ 1200 du catalogue communautaire, chacun disant ce qu'il supprime et ce que ça change. Les nettoyages lourds (Windows.old, DISM, CompactOS…) créent d'abord un point de restauration Windows. [Liste complète](docs/catalog.fr.md).
- **Automatisation** : des tâches de nettoyage tous les quelques jours, à jour et heure fixes, ou quand une appli se ferme. Nettoyages sans risque seulement, et chaque tâche montre exactement ce qu'elle supprimerait avant que tu l'actives. Export et import.
- **Conseils** (règles simples, sans IA) : installeurs téléchargés il y a plus de 30 jours, archives déjà extraites, jeux Steam pas lancés depuis 6 mois.
- **Vieux projets**, **doublons**, **photos et vidéos** (avec visionneuse intégrée) : libère de la place là où toi seul peux juger, avec un filet de sécurité.
- **Programmes** : désinstallation par le désinstalleur officiel, taille réelle, date du dernier lancement ; retrouve les restes de programmes désinstallés et les entrées mortes de la liste ; retire les applis préinstallées (Candy Crush, Actualités, Xbox…) d'une liste fermée, pour ton compte seulement, réinstallables depuis le Store.
- **Démarrage** : ce qui se lance avec Windows et la durée des derniers démarrages. Désactiver un élément ne supprime rien et se défait.
- **Santé et sécurité** (lecture seule) : disques, batterie, plantages, redémarrage en attente, antivirus, pare-feu, Secure Boot, BitLocker… Chaque alerte ouvre l'écran de Windows qui la règle. Pas un antivirus.
- **Raccourcis cassés**, **Cloud** (OneDrive et Dropbox : garder les gros fichiers en ligne uniquement), **Mises à jour et pilotes** (Windows Update et winget, sur clic).
- **Journal** de chaque action, **rapport pour une IA** (facultatif, hors ligne : un résumé Markdown à coller dans l'IA de ton choix), 8 langues, thèmes clair et sombre.
- **Déplacer vers un autre disque** : déplace un gros dossier personnel ; chaque fichier copié est vérifié avant le retrait de l'original, et le Journal peut tout remettre en place.

## Kleaner, CCleaner, BleachBit ou Assistant de stockage ?

| | Kleaner | CCleaner | BleachBit | Assistant de stockage |
|---|---|---|---|---|
| **Prix** | Gratuit | Versions gratuite et payante | Gratuit | Inclus dans Windows |
| **Open source** | Oui (MIT) | Non | Oui (GPLv3) | Non |
| **Explique chaque gros fichier : ce que c'est, ce qui casse** | Oui | Non | Non | Non |
| **Nettoyeur de registre** | Non, exprès | Oui | Pas de nettoyage général (certaines listes de fichiers récents) | Non |
| **Nettoyage programmé** | Oui, nettoyages sûrs seulement | Version payante | Par le Planificateur de tâches | Oui |
| **Version Linux** | Non | Non | Oui | Non |

Choisis Kleaner pour comprendre ce qui prend la place avant de supprimer. Choisis l'Assistant de stockage pour un nettoyage automatique sans rien installer, ou BleachBit pour Linux, l'effacement sécurisé ou la ligne de commande. Plus de détails : [une alternative gratuite et open source à CCleaner](https://swaks.org/fr/guides/ccleaner-alternative.html).

## Télécharger

1. Va dans [Releases](https://github.com/Swaksm/Kleaner/releases) et télécharge `kleaner.exe` et `kleaner.exe.sha256`.
2. Vérifie l'empreinte (PowerShell). Elle doit être identique au contenu de `kleaner.exe.sha256` :

```powershell
(Get-FileHash kleaner.exe -Algorithm SHA256).Hash.ToLower()
```

3. Lance `kleaner.exe`. Rien à installer : c'est un exe portable. Windows 10 ou 11 en 64 bits. La langue se change dans *Settings → Language*.

Tu préfères un installateur ? Télécharge plutôt `kleaner-setup.exe` (même vérification avec `kleaner-setup.exe.sha256`) : il installe Kleaner dans Program Files avec un raccourci dans le menu Démarrer, et se désinstalle depuis *Paramètres Windows → Applications*. Au premier lancement, Kleaner demande la langue, le thème, la vérification des mises à jour et le démarrage avec Windows.

Ou avec Scoop :

```powershell
scoop bucket add kleaner https://github.com/Swaksm/Kleaner
scoop install kleaner/kleaner
```

**Avertissement Windows (SmartScreen).** L'exe n'est pas encore signé (un certificat coûte cher pour un projet gratuit, et les programmes de signature pour l'open source demandent d'abord plus d'étoiles). Windows affiche « Windows a protégé votre ordinateur » : clique sur *Informations complémentaires* puis *Exécuter quand même*. Certains antivirus peuvent réagir parce que Kleaner supprime des fichiers et peut demander les droits admin. Tout le code est lisible ici, et l'exe est construit par GitHub Actions à partir de ce code : l'empreinte ci-dessus prouve que tu as bien cette version.

## Questions fréquentes

### Kleaner est-il sans danger ?

Kleaner est conçu pour qu'un mauvais clic ne te coûte pas tes fichiers. Les fichiers personnels et les restes de programmes vont seulement à la Corbeille. La suppression définitive se limite à une liste publique de caches et aux dossiers de projets que tes outils savent recréer. Rien n'est coché d'avance, et les liens et jonctions ne sont jamais suivis. Les éléments lourds (Windows.old, hibernation, anciens points de restauration) modifient Windows lui-même : lis d'abord ce que chacun annonce.

### Kleaner est-il vraiment gratuit ?

Oui. Kleaner est gratuit et open source sous licence MIT, sans version payante, sans pub et sans compte.

### Vais-je être déconnecté de mes sites ou perdre mes mots de passe ?

Non. Le nettoyage des navigateurs ne vise que les dossiers de cache, jamais les cookies, sessions, mots de passe ou l'historique.

### Kleaner nettoie-t-il le registre ?

Non, exprès : cela ne libère presque rien et peut casser des programmes. Kleaner n'écrit dans le registre que si tu lui demandes d'activer ou de désactiver un programme au démarrage, ou de retirer une entrée de programme morte (sauvegardée d'abord).

### Kleaner peut-il supprimer Windows.old et nettoyer WinSxS ?

Oui, en mode administrateur, dans les nettoyages lourds. Il supprime Windows.old (tu ne peux alors plus revenir à la version précédente de Windows) et nettoie WinSxS avec DISM, l'outil de Windows. Ne supprime jamais WinSxS à la main.

### Peut-on annuler un nettoyage ?

Les fichiers envoyés à la Corbeille se restaurent depuis le Journal tant que tu ne l'as pas vidée. Les caches supprimés ne se restaurent pas, mais les programmes les recréent.

### Kleaner tourne-t-il en arrière-plan ou nettoie-t-il tout seul ?

Seulement si tu le demandes. Tu peux créer des tâches de nettoyage (chaque semaine, à heure fixe, ou quand une appli se ferme) : chacune montre ce qu'elle supprimerait avant que tu l'actives, et les nettoyages lourds y sont interdits. Sans tâche, Kleaner ne nettoie rien tout seul. Les tâches tournent seulement si Kleaner est lancé : il peut donc démarrer tout seul avec Windows si tu veux, sans fenêtre, en arrière-plan. Il prévient aussi quand un disque est presque plein.

### Marche-t-il sous Windows 7, 8, macOS ou Linux ?

Non. Il faut Windows 10 ou 11 en 64 bits.

D'autres réponses : [dépannage](https://swaks.org/fr/kleaner/docs/troubleshooting.html).

## Guides

Libérer de l'espace sous Windows, pas à pas :

- [Libérer de l'espace disque sur Windows 11 sans rien casser](https://swaks.org/fr/guides/free-up-space-windows-11.html)
- [WinSxS, Temp, $WINDOWS.~BT : que peut-on supprimer ?](https://swaks.org/fr/guides/winsxs-temp-windows-bt.html)
- [Une alternative gratuite et open source à CCleaner](https://swaks.org/fr/guides/ccleaner-alternative.html)
- [Supprimer Windows.old sans risque](https://swaks.org/fr/guides/delete-windows-old.html)
- [hiberfil.sys : à quoi il sert et comment le retirer](https://swaks.org/fr/guides/hiberfil-sys.html)
- [Dossier AppData trop gros : que peut-on supprimer ?](https://swaks.org/fr/guides/appdata-too-big.html)

## Ce que Kleaner ne fait jamais

- Agir sans ta confirmation.
- Toucher à tes mots de passe, cookies, sessions ou historique.
- Nettoyer ou « réparer » le registre. Il n'y écrit que sur ta demande, et seulement deux choses : l'interrupteur d'un programme au démarrage, et le retrait d'une entrée de programme morte (sauvegardée d'abord dans un fichier .reg, restaurable depuis le Journal).
- Se connecter à Internet dans ton dos : **aucune télémétrie, aucune mise à jour automatique**.
- Demander les droits admin sans que tu cliques sur « Analyse complète (admin) ».
- Supprimer définitivement quoi que ce soit hors de la liste publique de caches et des dossiers de projets recréables que tu choisis. Les fichiers personnels vont toujours à la Corbeille.

## Aide à l'améliorer

- **Kleaner affiche « inconnu » pour quelque chose que tu reconnais ?** Clique sur son verdict, puis *Proposer une règle* : un formulaire GitHub s'ouvre dans ton navigateur, pré-rempli sans ton nom d'utilisateur. Tu le relis et tu décides de l'envoyer ou non. Voir [docs/rules.md](docs/rules.md) (en anglais).
- **Un bug ?** *À propos → Signaler un problème* prépare un rapport sans chemins personnels.
- Un cache absent du catalogue ? Ouvre un ticket avec le dossier et une source qui montre qu'il se supprime sans risque.

## Retirer Kleaner

*Paramètres → Retirer Kleaner* efface `%LOCALAPPDATA%\Kleaner` et `%LOCALAPPDATA%\com.swaksm.kleaner`. Supprime ensuite `kleaner.exe` (portable). Avec l'installateur, le désinstalleur de Windows s'ouvre juste après. Si tu as activé le démarrage avec Windows, coupe-le d'abord dans les Paramètres.

## Politique de signature du code

- **Construction.** Chaque fichier de release (`kleaner.exe`, `kleaner-setup.exe`) est construit par GitHub Actions à partir du code source tagué de ce dépôt ([.github/workflows/release.yml](.github/workflows/release.yml)), avec son empreinte SHA-256 publiée à côté. Rien n'est construit ni envoyé à la main.
- **Rôles.** Committer et relecteur : [Matthieu Izac (Swaksm)](https://github.com/Swaksm), seul mainteneur ; les changements d'autres contributeurs passent par une pull request qu'il relit. Approbateur : Matthieu Izac, qui approuve chaque release.
- **Confidentialité.** Ce programme ne transmet aucune information à d'autres systèmes en réseau, sauf demande expresse de l'utilisateur ou de la personne qui l'installe ou l'utilise. Son seul accès réseau automatique est la vérification de mise à jour facultative (désactivée par défaut), qui lit la liste publique des versions sur GitHub ; Windows Update, winget et l'installation d'une mise à jour ne vont en ligne que sur clic. [Politique de confidentialité](https://swaks.org/kleaner/privacy/).
- **Signature.** Les releases ne sont pas encore signées : voir l'avertissement SmartScreen plus haut.

## Développement

```bash
npm install
npm run tauri dev
npm test
npm run lint
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
npm run tauri build -- --no-bundle
```

Prérequis : Node 22+, Rust stable, Visual Studio Build Tools (C++). Spécification : [SPEC.md](SPEC.md). Avant chaque release : [docs/release-checklist.md](docs/release-checklist.md). Les captures viennent d'un mode démo avec de fausses données (`src/demo`) :

```bash
npm run demo:build
npm run demo:shots
```

## Crédits et licences

Créé par [swaks](https://github.com/Swaksm). Licence [MIT](LICENSE), sans garantie.

Le catalogue communautaire (`src-tauri/winapp2.json`) est dérivé de [Winapp2](https://github.com/MoscaDotTo/Winapp2), du projet Winapp2, sous licence [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Voir [WINAPP2-NOTICE.md](WINAPP2-NOTICE.md). Tout le reste est sous MIT.
