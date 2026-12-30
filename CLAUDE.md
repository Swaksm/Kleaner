# Kleaner — notes pour les sessions Claude

Nettoyeur Windows gratuit et open source (MIT), par swaks. Exe portable Tauri 2 (Rust) + React/TypeScript.
Spécification : `SPEC.md` (révisions en fin de fichier). README et `llms.txt` générés (ne pas les modifier à la main) : `node scripts/gen-readme.cjs .`

## Règles non négociables

- **Aucun réseau**, sauf la vérification de mise à jour optionnelle (désactivée par défaut, `api.github.com`, autorisée dans la CSP). Windows Update, winget et « Installer la mise à jour » (`updater.rs` : installateur de la release, SHA-256 vérifié, version installée seulement) ne contactent Internet que sur clic.
- **Suppression définitive** seulement dans les dossiers de `src-tauri/cleaners.json` et `src-tauri/winapp2.json` (vérifié par `guard::check_delete`), ou les dossiers régénérables de projets trouvés par la dernière analyse (`delete_artifacts`).
- **Fichiers personnels et restes de programmes** : Corbeille uniquement (`guard::check_trash`, restaurable depuis le Journal).
- **Déplacer vers un autre disque** (`mover.rs`) : seulement un gros dossier de la dernière analyse, strictement dans Bureau, Documents, Téléchargements, Images, Musique ou Vidéos (`guard::check_move`), sans lien, fichier système, fichier en ligne seulement, programme installé ni projet de code (dedans ou autour : `.git`, `Cargo.toml`, `package.json`…). Original renommé (refus s'il est ouvert), copie relue et comparée (blake3), original retiré seulement après ; destination jamais écrasée. Annulable depuis le Journal (`move_back`, seulement un déplacement du journal).
- **Tâches automatiques** (`tasks.rs`) : identifiants du catalogue seulement (jamais un chemin ni une commande), niveau `safe`, mode `delete`, sans `ask`, plus la Corbeille par date ; revérifié à l'enregistrement, à l'import et à chaque passage. Jamais activée sans l'essai à blanc, importée = désactivée, aucun programme fermé.
- **Registre** : aucun nettoyage ni « réparation ». Seulement, sur demande et réversible : `StartupApproved` (démarrage) et la suppression d'une entrée fantôme de la liste des programmes, après sauvegarde `.reg` (SPEC, révision 8).
- **Applis préinstallées** (`debloat.rs`) : liste fermée `KNOWN` seulement (test `NEVER` : Store, Edge, Photos, Calculatrice, Terminal, Bloc-notes, Paint, Caméra, identité Xbox, extensions, pilotes jamais proposés), compte courant seulement (`Remove-AppxPackage`, jamais les paquets provisionnés), rien de coché d'office, réinstallation par la page du Store.
- **Liens et jonctions jamais suivis.** Fichiers verrouillés ignorés et comptés.
- **Chaque action qui modifie le disque** écrit une ligne dans `%LOCALAPPDATA%\Kleaner\journal.log`.
- **Les commandes qui suppriment** n'acceptent que des éléments trouvés par la dernière liste côté Rust (`ScanState` : trashable = photos, vidéos et candidats doublons, artifacts, leftovers, cloud, apps, startup, shortcuts, ghosts, advice, preinstalled), jamais un chemin libre envoyé par l'interface : passer par `check_known`. Doublons : `keeps_a_copy` refuse d'enlever la dernière copie.
- **Kleaner ne devine jamais** : sans règle, le verdict est « inconnu ».

## Architecture

`src-tauri/src/` :
- `lib.rs` : commandes Tauri, `ScanState`, instance unique au démarrage.
- `guard.rs` : listes d'autorisation et de blocage, canonicalisation, refus des jonctions et des fichiers système. `delete_inside` : suppression du catalogue vérifiée sur le fichier ouvert (vrai chemin par `GetFinalPathNameByHandleW`, puis suppression de ce même fichier) : pas de course entre vérification et suppression ; secours `dispose_classic` avant Windows 10 1809.
- `scan.rs` : parcours parallèle (rayon). Produit top fichiers et dossiers, catégories, médias, doublons candidats, artifacts, arbre ≥ 64 Mo et espace des disques. Lecture en mode sauvegarde (`SeBackupPrivilege`) quand Kleaner est admin.
- `catalog.rs` + `cleaners.json` : nettoyages (mode `delete` ou `command`, niveau `safe` ou `heavy`), estimation, simulation (`preview`), `delete_project_dirs`.
- `knowledge.rs` + `knowledge.json` : verdicts. Ordre : règles précises → catalogue → programme propriétaire → règles générales → inconnu. Jokers `*`, `?`, `**`, captures `{1}`.
- `winapp2.rs` + `winapp2.json` : catalogue communautaire (Winapp2, CC BY-SA 4.0), converti et filtré (`entry_ok`), fusionné dans `catalog::all()` ; `catalog::base()` = le catalogue écrit à la main. Listes à compléter une par une, avec source et test : `DENY` (mots interdits), `ALLOW` (exceptions exactes), `CLOSE` (programmes à fermer). Exclusions Winapp2 dans le champ `exclude`. `regenerate` compte ce qui est écarté, `preview_real` fait un essai à blanc sur la machine. Voir `WINAPP2-NOTICE.md`.
- `mft.rs` : scan rapide NTFS (admin) : lit la MFT en lecture seule et alimente `scan::walk` ; retombe sur le parcours classique au moindre doute ; `KLEANER_NO_MFT=1` le coupe. Test réel (terminal admin) : `mft::tests::real`.
- `duplicates.rs` : taille → échantillon → blake3, contenu personnel seulement.
- `leftovers.rs` : restes de programmes désinstallés (AppData, Programs, dossiers d'outils ; Program Files et ProgramData signalés seulement). `find_for` : restes d'un programme que Kleaner vient de désinstaller (sans la règle des 30 jours).
- `mover.rs` : déplacer un dossier personnel vers `<disque>:\Kleaner moved\…` et le remettre à sa place. Déplacement interrompu (ligne `move-start` dont l'original `.kleaner-moving` existe encore) : encadré dans le Journal, `recover` remet l'original (copie partielle identique ou tronquée) ou termine le déplacement (original partiellement retiré), sinon ne touche à rien ; jamais un fichier supprimé sans copie identique.
- `programs.rs` : registre, taille réelle, dernier lancement (Prefetch, admin), désinstalleur officiel.
- `actions.rs` : Corbeille (fichiers, dossiers), restauration, rapport de bug, rapport pour IA.
- `onedrive.rs` : « Libérer de l'espace » (attributs +Unpinned -Pinned).
- `system.rs` : infos machine, Windows Update (COM, lecture), winget (tableau lu), fin de support Windows.
- `elevation.rs` : admin, relance UAC (`--relaunch`), privilège de sauvegarde, verrou d'instance unique (`.Dev` en debug).
- `tasks.rs` : tâches automatiques (`%LOCALAPPDATA%\Kleaner\tasks.json`) : déclencheurs (démarrage, intervalle, jour et heure, fermeture d'une appli), options, fil qui les lance, désactivation après 3 échecs, export et import. Événement `tasks-changed`. `CLEANING` (`lib.rs`) : un seul nettoyage à la fois.
- `tray.rs` : fenêtre créée à la demande (`"create": false`) et détruite à la fermeture quand Kleaner reste près de l'horloge (démarrage auto ou tâche activée) ; icône avec prochaine tâche, pause, Ouvrir / Quitter ; notification si un disque fixe a moins de 10 % libre (une fois par 24 h) ; au plus une fois par mois, rappel des Go que libéreraient les nettoyages sûrs (≥ 1 Go, date dans `%LOCALAPPDATA%\Kleaner\reminder`). Textes dans la langue de Windows.
- `autostart.rs` : démarrage avec Windows sur demande (tâche planifiée « Kleaner », à l'ouverture de session, `--minimized` ; admin seulement pour la version installée, l'exe portable démarre sans droits admin), journalisé ; changer le réglage demande l'admin. Version Store : `StartupTask` du paquet, sans admin.
- `store.rs` : version Microsoft Store (même exe dans le paquet MSIX `packaging/msix`) : pas de mise à jour intégrée, relance admin par l'alias du paquet, lancement par la tâche de démarrage détecté.
- `journal.rs` : journal JSON lignes.
- `startup.rs` : programmes au démarrage (Run, dossiers, tâches ; services en lecture seule), activation par `StartupApproved`.
- `shortcuts.rs` : raccourcis `.lnk` cassés.
- `advice.rs` : page Conseils, règles simples sans IA : installeurs de Téléchargements de plus de 30 jours, archives à côté d'un dossier du même nom, jeux Steam pas lancés depuis 6 mois (`appmanifest_*.acf`, `LastPlayed`). Fichiers → Corbeille (`trash_advice`), jeux → `steam://uninstall/<id>`.
- `restore.rs` : point de restauration avant un nettoyage lourd (case cochée par défaut ; point de moins de 24 h réutilisé, Windows n'en crée pas plus d'un par jour ; échec → l'interface demande avant de continuer). Journalisé.
- `debloat.rs` : applis préinstallées du Store (liste fermée, avertissements `debloat.warn.*`), retrait pour le compte courant, journalisé (`remove-app`).
- `health.rs` : santé et sécurité en lecture seule ; `PAGES` = liste fermée des écrans Windows ouvrables.
- `programs.rs` gère aussi les entrées fantômes (`ghosts`, `remove_ghost`, `restore_ghost`).

`src/` : `App.tsx` (5 espaces à onglets définis dans `lib/nav.ts`, Ctrl+1…5, Ctrl+K), `lib/useScan.ts` (analyse lancée de l'Accueil), `lib/tasks.ts` + `pages/Automation.tsx` + `TaskWizard`/`TaskFiles` (tâches), `pages/*`, `components/*`, `lib/api.ts` (seul point de contact avec Rust), `lib/scanStore.ts` (dernier résultat partagé), `lib/busy.ts` + `BusyOverlay` (fenêtre d'attente modale pendant les actions qui modifient le disque, appli figée ; progression `action-progress` et Arrêter pour `run_cleaners` : les nettoyages pas commencés sont sautés), `i18n/*.json` (8 langues : en, fr, es, de, it, pt, ru, zh). Textes du catalogue, des fiches et du bilan de santé (`catalog::Text`) : fr et en écrits à la main, les six autres dans `src-tauri/texts/<langue>.json` (clé = phrase anglaise exacte ; phrase absente ou modifiée → anglais), affichés via `tx`. Changer une phrase anglaise : mettre à jour ses traductions. Textes du code avec valeurs : gabarits `{nom}` + `Text::with` (un `format!` ne sera pas traduit).

## Commandes

```bash
npm test && npm run lint
npm run coverage                              # tests d'interface + couverture (seuils dans vite.config.ts, jamais baissés)
cargo llvm-cov --manifest-path src-tauri/Cargo.toml --summary-only   # couverture Rust (cargo install cargo-llvm-cov)
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
npm run tauri build -- --no-bundle            # exe release
npm run e2e:build && npm run e2e             # E2E sur le vrai exe (port DevTools de WebView2, bac à sable, sans pilote)
npm run demo:build && npm run demo:shots   # captures du README (mode demo, fausses données, Chrome sans fenêtre)
npm run demo:build && npm run demo:gif     # GIF du README (docs/img/demo.gif, ffmpeg requis : FFMPEG=<chemin> sinon)
```

Tests d'interface (`src/**/*.test.tsx`, Testing Library) : `src/test/tauri.ts` remplace Tauri par les réponses de la démo ; `answer(cmd, fn)` change une réponse, `sent(cmd)` rend les appels reçus ; aides dans `src/test/ui.ts`. `pages.test.tsx` ouvre chaque page dans les 8 langues et vérifie qu'ouvrir une page ne modifie rien. Côté Rust, une fonction qui lit la machine est séparée de celle qui décide (`disk_item`, `find_in`, `free_up_in`…) pour tester la décision ; `lib.rs::tests` appelle chaque commande destructive avec un chemin jamais listé.

Mode demo (`src/demo/`, `vite --mode demo`) : remplace Tauri par des données fictives (vraies règles de `knowledge.json` pour les verdicts). Jamais dans l'exe. Paramètres d'adresse : `page`, `lang`, `theme`, `autoscan`, `scan=0`, `scroll`, `tour`, `moved`, `tasks=0`, `paused`. Modifier l'interface ou les règles : relancer les captures.

Cargo n'est pas dans le PATH de PowerShell : préfixer `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
Mesures sur la vraie machine : tests `#[ignore]` (`scan::tests::bench`, `catalog::tests::estimate_real`, `knowledge::tests::real`, `duplicates::real`, `leftovers::tests::real`, `system::tests::real`) avec `--release -- --ignored --nocapture`.

## Sécurité : règles de code (audit du 30/12/2026)

- **Programme de Windows** : toujours `system::tool("…exe")` (chemin complet), jamais un nom seul ; winget par `winget_command()`. PowerShell : `ps_run`, `ps_json` ou `catalog::commands::powershell` (modules de Windows seulement, `PS_START`).
- **Droits admin sans invite** (démarrage, tâches) : `updater::is_protected()` (dans Program Files, lu dans HKLM), pas `is_installed()`.
- **Dossiers vitaux et personnels** (`guard::Vital`) : jamais vidés, même si `TEMP` pointe dessus.
- **Fichiers de `%LOCALAPPDATA%\Kleaner`** : modifiables par n'importe quel programme, donc revérifiés avant usage (`tasks::sane`, `programs::only_uninstall_keys`), et bloqués entre la vérification et l'usage (`updater::Setup`).
- **Fermeture pendant un nettoyage** : `catalog::QUITTING` arrête la suppression, la ligne du journal est écrite, puis Kleaner se ferme.
- **Actions GitHub** épinglées par empreinte (étiquette en commentaire).

## Pièges déjà rencontrés

- **Échappement des `\`** : `node -e '…'` et les heredocs bash ont cassé plusieurs fois des chemins Windows (`\n`, `\r`, `\v` devenus des caractères de contrôle). Écrire les scripts dans un fichier, ou utiliser l'outil Edit. Les tests de `catalog`, `knowledge` et `i18n` refusent les caractères de contrôle.
- **YAML** : un nom d'étape contenant « : » doit être entre guillemets.
- **Corbeille** : Windows masque parfois l'extension dans le nom renvoyé, et le crate `trash` restaurait sans extension. `same_item` compare le dossier en forme longue (`RUNNER~1`) et remet le vrai nom.
- **serde** : PowerShell renvoie du PascalCase, d'où `rename_all(deserialize = "PascalCase")`. Ne pas sérialiser en PascalCase vers l'interface.
- **TypeScript** cible pré-ES2021 : pas de `replaceAll`.
- **Fichier à choisir** : `<input type="file">` ne s'ouvre pas dans WebView2 quand Kleaner est admin. Passer par la fenêtre de Windows (`tasks::ask_where`).
- **Textes d'interface** : une phrase courte (`Intro`), le détail derrière « En savoir plus » ; barre commune des listes à cocher (`ListBar`) ; nom puis chemin (`FileName`). Dire « en arrière-plan », jamais « près de l'horloge ».
- **Vite** garde parfois un module périmé : redémarrer le serveur de prévisualisation.
- **Règles proposées** : le verdict « inconnu » a un bouton qui ouvre le formulaire `.github/ISSUE_TEMPLATE/rule-proposal.yml` (chemin sans nom d'utilisateur) ; format des règles dans `docs/rules.md`.
- **Doublons** : jamais les .dll, .exe ou bases de données (MySQL, Flutter et Riot en double sont normaux).
- **Restes** : WSL, les pilotes (Realtek…) et les outils en ligne de commande (pnpm, gh, uv…) sont exclus. Android (SDK, `.android`) est proposé sans Android Studio mais avec un avertissement (Flutter s'en sert) : on avertit, on n'empêche pas.
- **Analyse** : pas de suppression depuis les listes de gros fichiers (verdict + « Ouvrir » seulement).
- **Version** : `tauri.conf.json`, `Cargo.toml` et `package.json` portent la version stable (1.3.3) ; pour une rc, la vraie version (tag) arrive par `VITE_APP_VERSION` au build de la release (`appVersion()` côté interface, `app_version()` côté Rust). Sans elle, les rc se croiraient à jour.
- **winget** coupe les identifiants longs par « … » dans son tableau : ils sont ignorés (inutilisables avec `--id --exact`).
- **Erreurs** : Rust renvoie de l'anglais (aussi écrit au journal) ; `lib/errors.ts` traduit les plus courantes.

## Release

1. CI verte. `CHANGELOG.md` : la section « Unreleased » devient `## [X.Y.Z] - <date>` (lien en bas du fichier), une nouvelle « Unreleased » vide au-dessus ; notes longues dans `docs/release-notes/vX.Y.Z.md` (mises sur la release par `gh release edit --notes-file`). Chaque changement visible s'ajoute à « Unreleased » au moment où il est commité.
2. Passer la version dans `tauri.conf.json`, `src-tauri/Cargo.toml` et `package.json` pour une version stable, puis `git tag -a vX.Y.Z -m "vX.Y.Z" && git push origin vX.Y.Z` (`vX.Y.Z-rcN` pour une préversion).
3. `release.yml` compile, signe si `SIGNPATH_API_TOKEN` existe, publie l'exe portable, l'installateur NSIS `kleaner-setup.exe` (par machine : Program Files, jamais `%LOCALAPPDATA%\Kleaner` qui est le dossier de données) et leurs SHA-256 (pré-release si le tag contient `-`).
4. Mettre à jour `bucket/kleaner.json` (version, URL, hash). winget : `node packaging/winget/make-manifests.mjs <version>` puis soumission manuelle (`docs/distribution.md`).
5. Microsoft Store : `npm run msix` puis soumission dans Partner Center (`docs/distribution.md`).

## En cours

- **2.0.0** (#7, #8) : codée sur la branche `v2` (feu vert de swaks le 26/12/2026), wireframes dans `docs/wireframes/2.0.0.html`. Ne pas fusionner dans `main`, taguer ni publier (rc comprise) sans son accord. Reste à essayer en vrai : `docs/tests-manuels.md`, partie « 10 bis ». rc1 publiée le 27/12/2026, rc2 le 30/12/2026 (défauts de l'audit corrigés), rc3 le 30/12/2026 (pages allégées, bouton Importer en admin).
- **SignPath** : refusé pour l'instant (il faut plus d'étoiles et de visibilité) ; README sans mention de signature. À redemander plus tard. Une fois acceptée : projet `kleaner`, politique `release-signing`, configuration `portable-exe`, secret et variable dans GitHub (`docs/signing.md`).
- **E2E en CI** : à chaque push sur `main` et `v*`, avec un vrai nettoyage (`KLEANER_E2E_DESTRUCTIVE=1`, machine jetable seulement). `e2e/setup.mjs` : installation, démarrage admin, réinstallation, désinstallation. Plein écran non vérifiable là-bas (compte de moins d'une heure). Le port DevTools vient de la configuration (`e2e/build.mjs`) : WebView2 ignore la variable d'environnement quand Kleaner est admin.
- **Jamais testés en vrai** : nettoyages lourds (Windows.old, DISM, hibernation, points de restauration, CompactOS), création d'un point de restauration avant nettoyage lourd, retrait d'une appli préinstallée, recherche Windows Update, mise à jour d'une appli par winget, restauration et OneDrive dans l'exe.
- **Audit de novembre 2026** (v1.3.0, v1.3.1) : Windows.old supprimé par `catalog::commands::delete_tree` (privilèges sauvegarde + restauration, jamais `takeown`/`icacls`, liens retirés sans être suivis) ; un point d'analyse n'est un lien que s'il est « substitut de nom » (`scan::links_only`, `NAME_SURROGATE`) : dossiers OneDrive et Dropbox analysés ; `actions::bin_of` refuse avant l'envoi ce que la Corbeille effacerait pour de bon (pas de Corbeille, trop gros, sélection plus grosse que la Corbeille) ; restes de programmes envoyés un dossier à la fois (`ActionReport.failed`, issue #3) ; relance admin refusée sur un compte standard ; une 2e instance réveille la première par l'événement `Local\Kleaner.Show` ; `busy::useDiskVersion` relit l'espace libre après chaque action ; champ `ask` du catalogue (jamais coché d'office, ex. `dev-maven`). Jamais testés en vrai : `delete_tree` en admin sur un vrai Windows.old, réveil d'une instance admin cachée, compte standard, retrait de la tâche par le désinstalleur, recréation sans admin de l'ancienne tâche du portable.
- **Durcissement de novembre 2026 (après la 1.3.2)** : tests de la garde (liens symboliques, sautés sans droits mais faits par le CI admin ; `\\.\`, `GLOBALROOT`, volumes, `\\?\` et `..`, flux NTFS, liens physiques, espaces et points finaux, noms courts) ; `delete_inside` comparé à l'ancienne décision sur la vraie machine (`catalog::tests::old_and_new_deletion_agree`, 16 421 fichiers, 0 écart hors fichiers verrouillés) ; réparation des déplacements interrompus. Jamais testés en vrai : réparation après une vraie coupure, `dispose_classic` sur un vieux Windows 10.
- **Scan rapide NTFS** : vérifié sur le vrai C: (2 s contre 8 à 21 s, écart 3 % d'espace dû aux recouvrements MSIX). Pas vérifié : volumes avec secteurs de 4 Ko, MFT très fragmentée, exFAT/ReFS (retombent sur le classique).
- **Feuille de route v0.3+ réalisée** (T18 à T22, `SPEC.md` révision 8) : démarrage, raccourcis cassés, santé et sécurité, entrées fantômes, Dropbox. Jamais testés dans l'exe : désactivation d'un élément de démarrage, suppression d'une entrée fantôme, durées de démarrage (admin). Pas de « nettoyage du registre » ni de « boosts ».
- **Installateur et assistant** (issue #2) : setup NSIS, assistant au premier lancement (`Setup.tsx` : langue, thème, mises à jour, démarrage avec Windows). Installation, tâche de démarrage, lancement réduit et désinstallation vérifiés en mode silencieux par `e2e/setup.mjs`.
- **Visite guidée** (`Tour.tsx`) : demandée à la fin de l'assistant (`localStorage.tour` = `pending`, puis `done` ; survit à une relance en admin), relançable depuis Paramètres ; voile + halo sur les éléments `data-tour="…"`, l'appli derrière est `inert`. Demo : `?tour`.
- **Visuel** : effet Mica (Windows 11, fenêtre `transparent`, le CSS peint le fond ; classe `html.mica`), icônes de navigation (Lucide), raccourcis Ctrl+1…5, Ctrl+K et F5. Jamais vus en vrai : Mica sous la barre latérale, icône près de l'horloge, notification de disque plein.
- **Départ** : `src-tauri/windows/hooks.nsh` ouvre `swaks.org/kleaner/?bye#feedback` après une vraie désinstallation (désinstalleur lancé depuis `%TEMP%`, jamais en silencieux ni pendant une réinstallation) ; « Retirer Kleaner » en portable ouvre la même page. Jamais testé en vrai.
- Première version stable : v1.0.0 (`checkver` de Scoop actif). Dernière : v1.3.3 (Scoop à jour ; manifestes winget 1.3.3 générés, PR volontairement pas ouverte).
- **winget** : Kleaner pas encore dans winget. PR de 1.0.0 (`microsoft/winget-pkgs#459660`, « New-Package », validation passée) en attente de relecture par Microsoft depuis le 22/10/2026 ; 1.1.0 (#460919), 1.2.0 (#466544), 1.3.0 (#481466), 1.3.1 (#484189) et 1.3.2 (#489993) attendent derrière. Soumission par l'API GitHub (branche `Swaks.Kleaner-<version>` sur le fork `Swaksm/winget-pkgs`, pas de clone) ; à chaque PR, swaks répond lui-même `@microsoft-github-policy-service agree` (CLA).
- **Microsoft Store** (Store ID `9N00P7TVWDMM`) : v1.2.0 refusée le 09/11/2026 : `unvirtualizedResources` refusé (justification trop vague), `allowElevation` encore en examen. Nouvelle justification enregistrée dans Partner Center (champ de 500 caractères au plus + « Additional Testing Information », texte dans `docs/store/capabilities.md`). Paquet prêt : `src-tauri/target/msix/Kleaner_1.3.1.0_x64.msix` (fait avec l'exe de la release, même hash). À faire : attendre l'e-mail de Microsoft sur `allowElevation`, puis swaks dépose le `.msix` à la place de la 1.2.0 (le navigateur intégré ne peut pas choisir un fichier) et « Resubmit for certification ». Jamais testés en vrai : installation du paquet, relance admin par l'alias, `StartupTask`.
