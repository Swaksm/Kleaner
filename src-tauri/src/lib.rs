pub mod actions;
pub mod advice;
pub mod autostart;
pub mod catalog;
pub mod debloat;
pub mod duplicates;
pub mod elevation;
pub mod guard;
pub mod health;
pub mod journal;
pub mod knowledge;
pub mod leftovers;
pub mod mft;
pub mod mover;
pub mod onedrive;
pub mod programs;
pub mod restore;
pub mod scan;
pub mod shortcuts;
pub mod startup;
pub mod store;
pub mod system;
pub mod tasks;
pub mod tray;
pub mod updater;
pub mod winapp2;

use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager, State};

/// Version affichée : le tag de la release (« v0.1.0-rc14 », injecté au build), sinon celle de Cargo.
pub fn app_version() -> &'static str {
    option_env!("VITE_APP_VERSION").map_or(env!("CARGO_PKG_VERSION"), |v| v.trim_start_matches('v'))
}

/// Règle de Kleaner : une commande qui modifie le disque n'accepte que des éléments de la dernière liste affichée.
fn check_known(asked: &[String], known: &[String]) -> Result<(), String> {
    match asked.iter().find(|a| !known.contains(a)) {
        Some(a) => Err(format!("Refused: {a} was not in the last list")),
        None => Ok(()),
    }
}

/// Une copie reste toujours : refuse si un groupe de doublons perdrait toutes ses copies encore présentes.
fn keeps_a_copy(asked: &[String], groups: &[Vec<String>]) -> Result<(), String> {
    for g in groups {
        let touched = g.iter().find(|p| asked.contains(p));
        let kept = g.iter().any(|p| !asked.contains(p) && Path::new(p).exists());
        if let (Some(p), false) = (touched, kept) {
            return Err(format!("Refused: {p} is the last copy left"));
        }
    }
    Ok(())
}

#[derive(Serialize)]
struct JournalView {
    path: String,
    entries: Vec<journal::Entry>,
}

/// `tasks` : seulement les lignes écrites par les tâches automatiques.
#[tauri::command]
fn read_journal(limit: usize, tasks: Option<bool>) -> Result<JournalView, String> {
    let dir = journal::data_dir();
    // Les `limit` dernières lignes, plus toutes les actions plus anciennes qu'on peut encore annuler
    // (et les retours de déplacement, qui disent qu'un déplacement est déjà annulé) : leur bouton Restaurer ne disparaît pas.
    const UNDOABLE: [&str; 5] = ["trash", "trash-leftovers", "ghost-remove", "move", "move-back"];
    let all = journal::read_last(&dir, usize::MAX).map_err(|e| e.to_string())?;
    let only_tasks = tasks.unwrap_or(false);
    let entries = all.into_iter().filter(|e| !only_tasks || e.task.is_some()).enumerate().filter(|(i, e)| *i < limit || UNDOABLE.contains(&e.action.as_str())).map(|(_, e)| e).collect();
    Ok(JournalView { path: dir.join("journal.log").display().to_string(), entries })
}

/// Page d'avis ouverte au départ (rien d'obligatoire), dans le navigateur habituel.
const FEEDBACK_PAGE: &str = "https://swaks.org/kleaner/?bye#feedback";

/// Version installée (installateur) : la mise à jour peut se faire en un clic.
#[tauri::command]
fn is_installed() -> bool {
    updater::is_installed()
}

/// Mise à jour en un clic : télécharge l'installateur de `version`, vérifie son SHA-256, le lance, puis ferme Kleaner.
#[tauri::command]
async fn install_update(app: tauri::AppHandle, version: String) -> Result<(), String> {
    if store::is_packaged() {
        return Err("Refused: Microsoft Store version, updates come from the Store".into());
    }
    if !updater::is_installed() {
        return Err("Refused: portable version, download it from the website".into());
    }
    let dir = journal::data_dir();
    let v = version.clone();
    let setup = tauri::async_runtime::spawn_blocking(move || updater::download(&v, &dir.join("updates"))).await.map_err(|e| e.to_string())??;
    updater::launch(&setup, &version, &journal::data_dir())?;
    app.exit(0);
    Ok(())
}

/// Espace libéré par Kleaner depuis le début (octets, date de la première action).
#[tauri::command]
fn freed_total() -> Result<(u64, u64), String> {
    journal::freed_total(&journal::data_dir()).map_err(|e| e.to_string())
}

/// Efface toutes les données de Kleaner puis quitte. L'exe portable reste à supprimer à la main.
#[tauri::command]
fn remove_kleaner_data(app: tauri::AppHandle) -> Result<(), String> {
    let ours = journal::data_dir();
    // Dossier WebView2 (localStorage, cache) : %LOCALAPPDATA%\<identifier>.
    let webview = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
    let named = |p: &Path, name: &str| p.is_absolute() && p.file_name().is_some_and(|n| n == name);
    if !named(&ours, "Kleaner") || !named(&webview, &app.config().identifier) {
        return Err("Unexpected data folders, nothing was deleted.".into());
    }
    // Un exe Kleaner rangé dans le dossier de données serait effacé avec lui.
    if std::env::current_exe().is_ok_and(|exe| exe.starts_with(&ours)) {
        return Err("Kleaner itself is in its data folder, nothing was deleted.".into());
    }
    // Sinon la tâche de démarrage resterait, pointant vers un Kleaner effacé.
    if autostart::exists() {
        autostart::set(false, &ours).map_err(|e| format!("Turn off \"Start with Windows\" first ({e}). Nothing was deleted."))?;
    }
    // Version installée : son désinstalleur s'ouvre ensuite, avec sa propre confirmation.
    let uninstall = std::env::current_exe()
        .ok()
        .filter(|_| updater::is_installed())
        .and_then(|exe| exe.parent().map(|d| d.join("uninstall.exe")))
        .filter(|u| u.is_file())
        // Portable : la page d'avis s'ouvre ici ; installée : c'est le désinstalleur qui l'ouvre (windows/hooks.nsh).
        .map_or(format!(" & explorer.exe \"{FEEDBACK_PAGE}\""), |u| format!(" & start \"\" \"{}\"", u.display()));
    // WebView2 verrouille ses fichiers tant que l'appli tourne : on supprime 2 s après la fermeture.
    std::process::Command::new(system::tool("cmd.exe"))
        // `ping` et `explorer` sont cherchés d'abord dans le dossier courant : celui de Windows, pas Téléchargements.
        .current_dir(system::system32())
        .raw_arg(format!(
            "/C ping -n 3 127.0.0.1 >nul & rmdir /S /Q \"{}\" & rmdir /S /Q \"{}\"{uninstall}",
            ours.display(),
            webview.display()
        ))
        .creation_flags(system::CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn mica() -> bool {
    tray::MICA.load(Relaxed)
}

#[derive(Default)]
struct ScanState {
    cancel: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    /// Résultats de la dernière analyse gardés côté Rust (trop gros, ou vérifiés avant suppression).
    dups: Arc<Mutex<Vec<scan::DupCandidate>>>,
    /// Fichiers que l'interface peut envoyer à la Corbeille : photos, vidéos et candidats doublons de la dernière analyse.
    trashable: Arc<Mutex<Vec<String>>>,
    dup_groups: Arc<Mutex<Vec<Vec<String>>>>,
    artifacts: Arc<Mutex<Vec<String>>>,
    dup_cancel: Arc<AtomicBool>,
    leftovers: Arc<Mutex<Vec<leftovers::Leftover>>>,
    /// Programmes dont Kleaner a lancé le désinstalleur : leurs restes sont cherchés une fois qu'ils ont disparu.
    uninstalled: Arc<Mutex<Vec<programs::Program>>>,
    leftovers_for: Arc<Mutex<Vec<leftovers::Leftover>>>,
    /// Plus gros dossiers de la dernière analyse : seuls candidats au déplacement vers un autre disque.
    dirs: Arc<Mutex<Vec<String>>>,
    move_cancel: Arc<AtomicBool>,
    cloud: Arc<Mutex<Vec<String>>>,
    apps: Arc<Mutex<Vec<String>>>,
    startup: Arc<Mutex<Vec<String>>>,
    shortcuts: Arc<Mutex<Vec<String>>>,
    ghosts: Arc<Mutex<Vec<String>>>,
    /// Conseils : fichiers (installeurs, archives) envoyables à la Corbeille, et jeux Steam désinstallables.
    advice_files: Arc<Mutex<Vec<String>>>,
    advice_games: Arc<Mutex<Vec<u32>>>,
    /// Applis préinstallées de la dernière liste (nom complet du paquet).
    preinstalled: Arc<Mutex<Vec<String>>>,
    /// Déplacements interrompus de la dernière recherche (original renommé).
    interrupted: Arc<Mutex<Vec<String>>>,
}

#[derive(Serialize, Clone)]
struct ScanProgress {
    files: u64,
    bytes: u64,
    denied: u64,
}

/// Lance l'analyse de tous les disques fixes en arrière-plan.
/// Événements : `scan-progress` toutes les 250 ms, puis `scan-done` avec le résultat.
// async : lire l'espace d'un lecteur réseau injoignable prend des dizaines de secondes, la fenêtre ne doit pas se figer.
#[tauri::command]
async fn start_scan(app: tauri::AppHandle, state: State<'_, ScanState>, roots: Option<Vec<String>>) -> Result<(), String> {
    // Seules des racines de disques réellement présents sont acceptées ; par défaut, les disques fixes.
    let roots: Vec<PathBuf> = match roots {
        None => scan::fixed_drives(),
        Some(asked) => {
            let present: Vec<String> =
                tauri::async_runtime::spawn_blocking(scan::drives).await.map_err(|e| e.to_string())?.into_iter().map(|d| d.root).collect();
            let mut out = Vec::new();
            for r in asked {
                if !present.iter().any(|p| p.eq_ignore_ascii_case(&r)) {
                    return Err(format!("Unknown drive: {r}"));
                }
                out.push(PathBuf::from(r));
            }
            out
        }
    };
    if roots.is_empty() {
        return Err("No drive selected".into());
    }
    if state.running.swap(true, Relaxed) {
        return Err("A scan is already running".into());
    }
    state.cancel.store(false, Relaxed);
    let (cancel, running) = (state.cancel.clone(), state.running.clone());
    let (dups, artifacts, trashable, dirs) = (state.dups.clone(), state.artifacts.clone(), state.trashable.clone(), state.dirs.clone());
    std::thread::spawn(move || {
        let progress = Arc::new(scan::Progress::default());
        let done = Arc::new(AtomicBool::new(false));
        let ticker = {
            let (app, progress, done) = (app.clone(), progress.clone(), done.clone());
            std::thread::spawn(move || {
                while !done.load(Relaxed) {
                    let p = ScanProgress {
                        files: progress.files.load(Relaxed),
                        bytes: progress.bytes.load(Relaxed),
                        denied: progress.denied.load(Relaxed),
                    };
                    let _ = app.emit("scan-progress", p);
                    std::thread::sleep(Duration::from_millis(250));
                }
            })
        };
        let (result, candidates) = scan::scan_full(&roots, &cancel, &progress);
        *trashable.lock().unwrap() = result
            .videos
            .iter()
            .chain(&result.images)
            .map(|i| i.path.clone())
            .chain(candidates.iter().map(|c| c.path.display().to_string()))
            .collect();
        *dups.lock().unwrap() = candidates;
        *artifacts.lock().unwrap() = result.artifacts.iter().map(|a| a.path.clone()).collect();
        *dirs.lock().unwrap() = result.top_dirs.iter().map(|d| d.path.clone()).collect();
        done.store(true, Relaxed);
        let _ = ticker.join();
        let _ = app.emit("scan-done", &result);
        running.store(false, Relaxed);
    });
    Ok(())
}

#[tauri::command]
fn cancel_scan(state: State<ScanState>) {
    state.cancel.store(true, Relaxed);
}

/// Hors du fil principal : des centaines de photos ou de doublons figeraient la fenêtre.
#[tauri::command]
async fn move_to_trash(paths: Vec<String>, state: State<'_, ScanState>) -> Result<actions::ActionReport, String> {
    check_known(&paths, &state.trashable.lock().unwrap())?;
    keeps_a_copy(&paths, &state.dup_groups.lock().unwrap())?;
    // Supprimé ailleurs depuis l'analyse : rien à faire pour lui, les autres partent quand même.
    let paths: Vec<_> = paths.into_iter().map(PathBuf::from).filter(|p| p.symlink_metadata().is_ok()).collect();
    if paths.is_empty() {
        return Ok(actions::ActionReport { files: 0, bytes: 0, ..Default::default() });
    }
    tauri::async_runtime::spawn_blocking(move || actions::trash_files(&paths, &guard::Protected::from_env(), &journal::data_dir()))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
struct CleanersView {
    elevated: bool,
    cleaners: &'static [catalog::Cleaner],
}

#[tauri::command]
fn list_cleaners() -> CleanersView {
    CleanersView { elevated: elevation::is_elevated(), cleaners: catalog::all() }
}

/// Estimation de chaque entrée (lecture seule). Entrées admin ignorées sans droits admin.
#[tauri::command]
async fn estimate_cleaners() -> Result<Vec<catalog::CleanReport>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let elevated = elevation::is_elevated();
        let processes = catalog::process_list();
        // En parallèle : plus de 1 000 entrées, environ 8 s une par une.
        use rayon::prelude::*;
        catalog::all()
            .par_iter()
            .filter(|c| elevated || !c.admin)
            .map(|c| {
                let mut r = catalog::estimate(c);
                r.blocked_by = catalog::running_in(&processes, &c.close);
                r
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

/// Arrêt demandé depuis la fenêtre d'attente : les nettoyages pas encore commencés ne sont pas lancés.
static CLEAN_STOP: AtomicBool = AtomicBool::new(false);

#[derive(Serialize, Clone)]
struct ActionProgress {
    done: usize,
    total: usize,
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    deletion: Option<DeletionProgress>,
}

#[derive(Serialize, Clone)]
struct DeletionProgress {
    path: String,
    files: u64,
    bytes: u64,
}

impl ActionProgress {
    fn track_deletion(
        mut self,
        app: &tauri::AppHandle,
    ) -> impl FnMut(&Path, &catalog::CleanReport) + '_ {
        let mut last_update: Option<Instant> = None;
        move |path, report| {
            let now = Instant::now();
            if last_update.is_some_and(|last| now.duration_since(last) < Duration::from_millis(150))
            {
                return;
            }
            last_update = Some(now);
            self.deletion = Some(DeletionProgress {
                path: path.display().to_string(),
                files: report.files,
                bytes: report.bytes,
            });
            let _ = app.emit("action-progress", &self);
        }
    }
}

/// Événement `action-progress` avant chaque nettoyage. Rend seulement les rapports des nettoyages lancés.
#[tauri::command]
async fn run_cleaners(app: tauri::AppHandle, ids: Vec<String>) -> Result<Vec<catalog::CleanReport>, String> {
    CLEAN_STOP.store(false, Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        // Une tâche automatique tourne peut-être : on attend sa fin, jamais deux nettoyages en même temps.
        let _one = catalog::CLEANING.lock().unwrap_or_else(|e| e.into_inner());
        let dir = journal::data_dir();
        let total = ids.len();
        ids.iter()
            .enumerate()
            .take_while(|_| !CLEAN_STOP.load(Relaxed) && !catalog::QUITTING.load(Relaxed))
            .map(|(done, id)| {
                let progress = ActionProgress {
                    done,
                    total,
                    label: id.clone(),
                    deletion: None,
                };
                let _ = app.emit("action-progress", &progress);
                match catalog::get(id) {
                    None => catalog::CleanReport {
                        id: id.clone(),
                        error: Some("Unknown item".into()),
                        ..Default::default()
                    },
                    Some(c) => catalog::execute(c, &dir, &mut progress.track_deletion(&app))
                        .unwrap_or_else(|e| catalog::CleanReport {
                            id: id.clone(),
                            error: Some(e),
                            ..Default::default()
                        }),
                }
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn cancel_action() {
    CLEAN_STOP.store(true, Relaxed);
}

/// Relance Kleaner en admin puis ferme cette instance. Si l'UAC est refusé, on reste ouvert.
#[tauri::command]
fn is_elevated() -> bool {
    elevation::is_elevated()
}

#[tauri::command]
fn relaunch_admin(app: tauri::AppHandle) -> Result<(), String> {
    elevation::relaunch_as_admin()?;
    app.exit(0);
    Ok(())
}

/// Version Microsoft Store : pas de mise à jour intégrée, démarrage sans droits admin.
#[tauri::command]
fn is_store() -> bool {
    store::is_packaged()
}

/// Démarrage avec Windows (tâche planifiée, réduit, admin ; Store : tâche de démarrage du paquet).
#[tauri::command]
async fn autostart_enabled() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(autostart::enabled).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_autostart(on: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || autostart::set(on, &journal::data_dir())).await.map_err(|e| e.to_string())?
}

/// Avant un nettoyage lourd (case cochée par défaut). Sans admin, Windows refuse : l'interface demande quoi faire.
#[tauri::command]
async fn create_restore_point() -> Result<restore::Outcome, String> {
    tauri::async_runtime::spawn_blocking(|| restore::create(&journal::data_dir())).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn monthly_reminder() -> bool {
    tray::reminder_enabled()
}

#[tauri::command]
fn set_monthly_reminder(on: bool) -> Result<(), String> {
    tray::set_reminder(on).map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_programs() -> Result<Vec<programs::Program>, String> {
    tauri::async_runtime::spawn_blocking(programs::list).await.map_err(|e| e.to_string())
}

/// Taille réelle des dossiers d'installation (peut prendre quelques secondes).
#[tauri::command]
async fn program_sizes() -> Result<Vec<programs::RealSize>, String> {
    tauri::async_runtime::spawn_blocking(|| programs::real_sizes(&programs::list()))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn uninstall_program(id: String, state: State<'_, ScanState>) -> Result<(), String> {
    let program = programs::uninstall(&id, &journal::data_dir())?;
    state.uninstalled.lock().unwrap().push(program);
    Ok(())
}

#[tauri::command]
fn save_report(content: String) -> Result<String, String> {
    actions::save_report(&content, &journal::data_dir()).map(|p| p.display().to_string())
}

/// Autorise la fenêtre à lire ce seul fichier (photo ou vidéo) pour l'afficher. Rien d'autre n'est ouvert.
#[tauri::command]
fn preview_media(app: tauri::AppHandle, path: String) -> Result<String, String> {
    let file = actions::check_media(Path::new(&path))?;
    app.asset_protocol_scope().allow_file(&file).map_err(|e| e.to_string())?;
    Ok(file.display().to_string())
}

#[tauri::command]
fn open_media(path: String) -> Result<(), String> {
    actions::open_media(Path::new(&path))
}

/// Verdict « qu'est-ce que c'est / est-ce que ça casse » pour un lot de chemins. Lecture seule.
#[tauri::command]
async fn explain_paths(paths: Vec<String>) -> Result<Vec<knowledge::Explanation>, String> {
    tauri::async_runtime::spawn_blocking(move || knowledge::explain_all(&paths)).await.map_err(|e| e.to_string())
}

/// Hors du fil de la fenêtre : un lecteur réseau injoignable met longtemps à répondre.
#[tauri::command]
async fn list_drives() -> Result<Vec<scan::DriveInfo>, String> {
    tauri::async_runtime::spawn_blocking(scan::drives).await.map_err(|e| e.to_string())
}

#[derive(Serialize, Clone)]
struct DupProgress {
    done: u64,
    total: u64,
}

/// Cherche les doublons parmi les fichiers de la dernière analyse. Événements `dup-progress`.
#[tauri::command]
async fn find_duplicates(app: tauri::AppHandle, state: State<'_, ScanState>) -> Result<Vec<duplicates::DupGroup>, String> {
    let candidates = state.dups.lock().unwrap().clone();
    if candidates.is_empty() {
        return Err("Run a scan first".into());
    }
    state.dup_cancel.store(false, Relaxed);
    let cancel = state.dup_cancel.clone();
    let home = home()?;
    let mut stop = mover::personal_roots(&home);
    stop.push(home);
    let groups = tauri::async_runtime::spawn_blocking(move || {
        duplicates::find(duplicates::outside_projects(candidates, &stop), &cancel, &|done, total| {
            let _ = app.emit("dup-progress", DupProgress { done, total });
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    *state.dup_groups.lock().unwrap() = groups.iter().map(|g| g.files.iter().map(|f| f.path.clone()).collect()).collect();
    Ok(groups)
}

#[tauri::command]
fn cancel_duplicates(state: State<ScanState>) {
    state.dup_cancel.store(true, Relaxed);
}

/// Supprime des dossiers régénérables de projets. Seuls ceux trouvés par la dernière analyse sont acceptés.
#[tauri::command]
async fn delete_artifacts(
    app: tauri::AppHandle,
    paths: Vec<String>,
    state: State<'_, ScanState>,
) -> Result<catalog::CleanReport, String> {
    check_known(&paths, &state.artifacts.lock().unwrap())?;
    let dirs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    tauri::async_runtime::spawn_blocking(move || {
        let progress = ActionProgress {
            done: 0,
            total: 0,
            label: String::new(),
            deletion: None,
        };
        let _one = catalog::CLEANING.lock().unwrap_or_else(|e| e.into_inner());
        catalog::delete_project_dirs(
            &dirs,
            &journal::data_dir(),
            &mut progress.track_deletion(&app),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
struct PreviewEntry {
    id: String,
    files: u64,
    bytes: u64,
    sample: Vec<scan::Item>,
}

#[derive(Serialize)]
struct PreviewView {
    entries: Vec<PreviewEntry>,
    /// Liste complète enregistrée dans les rapports de Kleaner.
    file: String,
}

/// Simulation : ce que les nettoyages choisis supprimeraient, fichier par fichier. Ne supprime rien.
#[tauri::command]
async fn preview_cleaners(ids: Vec<String>) -> Result<PreviewView, String> {
    preview(ids.iter().filter_map(|id| catalog::get(id).cloned()).collect()).await
}

async fn preview(cleaners: Vec<catalog::Cleaner>) -> Result<PreviewView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut text = String::new();
        let mut entries = Vec::new();
        for c in &cleaners {
            let (r, list) = catalog::preview(c);
            text.push_str(&format!("## {} — {} files, {} bytes\n", c.label.en, r.files, r.bytes));
            if let Some(cmd) = &c.command {
                text.push_str(&format!("command: {cmd}\n"));
            }
            for (p, size) in &list {
                text.push_str(&format!("{size}\t{p}\n"));
            }
            text.push('\n');
            let sample = list.iter().take(200).map(|(p, size)| scan::Item { size: *size, path: p.clone(), modified: 0 }).collect();
            entries.push(PreviewEntry { id: c.id.clone(), files: r.files, bytes: r.bytes, sample });
        }
        let dir = journal::data_dir().join("rapports");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        // Toujours le même fichier : les aperçus (parfois des millions de lignes) ne s'accumulent pas.
        let file = dir.join("cleanup-preview.txt");
        std::fs::write(&file, text).map_err(|e| e.to_string())?;
        Ok(PreviewView { entries, file: file.display().to_string() })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Essai à blanc d'une tâche, avec ses options (âge des fichiers, Corbeille par date). Ne supprime rien.
#[tauri::command]
async fn preview_task(task: tasks::Task) -> Result<PreviewView, String> {
    preview(tasks::cleaners_of(task)?).await
}

#[tauri::command]
fn list_tasks() -> tasks::TasksView {
    tasks::view()
}

#[tauri::command]
fn task_choices() -> tasks::Choices {
    tasks::choices()
}

// async : ces commandes refont le menu de l'icône, ce qui attend le fil de l'interface.
#[tauri::command]
async fn save_task(app: tauri::AppHandle, id: Option<u32>, task: tasks::Task, enabled: bool) -> Result<u32, String> {
    tasks::save(&app, id, task, enabled)
}

#[tauri::command]
async fn enable_task(app: tauri::AppHandle, id: u32, on: bool) -> Result<(), String> {
    tasks::enable(&app, id, on)
}

#[tauri::command]
async fn delete_task(app: tauri::AppHandle, id: u32) -> Result<(), String> {
    tasks::delete(&app, id)
}

#[tauri::command]
async fn pause_tasks(app: tauri::AppHandle, on: bool) -> Result<(), String> {
    tasks::pause(&app, on)
}

/// « Lancer maintenant ». Événement `action-progress` comme un nettoyage à la main, Arrêter compris.
#[tauri::command]
async fn run_task(app: tauri::AppHandle, id: u32) -> Result<tasks::Last, String> {
    CLEAN_STOP.store(false, Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        let mut last_update: Option<Instant> = None;
        tasks::run_now(&app, id, &|| CLEAN_STOP.load(Relaxed), &mut |done, total, label, deletion| {
            let now = Instant::now();
            if deletion.is_some() && last_update.is_some_and(|l| now.duration_since(l) < Duration::from_millis(150)) {
                return;
            }
            last_update = Some(now);
            let deletion = deletion.map(|(path, r)| DeletionProgress { path: path.display().to_string(), files: r.files, bytes: r.bytes });
            let _ = app.emit("action-progress", ActionProgress { done, total, label: label.to_string(), deletion });
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Fenêtre à qui appartiennent les fenêtres « Ouvrir » et « Enregistrer sous ».
fn main_hwnd(app: &tauri::AppHandle) -> isize {
    app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize)
}

/// Exporte des tâches là où l'utilisateur le choisit. `None` : annulé.
#[tauri::command]
async fn export_tasks(app: tauri::AppHandle, ids: Vec<u32>, name: String) -> Result<Option<String>, String> {
    let text = tasks::export(&ids)?;
    let owner = main_hwnd(&app);
    // Nom proposé sans caractère interdit dans un nom de fichier.
    let safe: String = name.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '-' } else { c }).take(80).collect();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = tasks::ask_where(owner, Some(&format!("{safe}.kleaner.json"))) else { return Ok(None) };
        let mut e = journal::Entry::new("tasks-export");
        e.paths = vec![path.display().to_string()];
        e.files = ids.len() as u64;
        let done = std::fs::write(&path, text).map_err(|e| e.to_string());
        e.error = done.as_ref().err().cloned();
        let _ = journal::append(&journal::data_dir(), &e);
        done.map(|_| Some(path.display().to_string()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Fichier de tâches choisi dans la fenêtre de Windows : (nom, texte). `None` : annulé. Le chemin ne vient jamais de l'interface.
#[tauri::command]
async fn pick_tasks(app: tauri::AppHandle) -> Result<Option<(String, String)>, String> {
    let owner = main_hwnd(&app);
    tauri::async_runtime::spawn_blocking(move || tasks::ask_where(owner, None).map(|p| tasks::read_file(&p)).transpose()).await.map_err(|e| e.to_string())?
}

/// Aperçu d'un fichier de tâches : ajouté, déjà pris, refusé. Ne change rien.
#[tauri::command]
fn check_import(text: String) -> Result<Vec<tasks::ImportItem>, String> {
    tasks::read_shared(&text)
}

#[tauri::command]
async fn import_tasks(app: tauri::AppHandle, text: String, choices: Vec<tasks::Choice>) -> Result<usize, String> {
    tasks::import(&app, &text, &choices)
}

/// La tâche « Démarrer avec Windows » lance un exe qui n'existe plus (Kleaner portable déplacé).
#[tauri::command]
async fn autostart_broken() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(autostart::broken).await.map_err(|e| e.to_string())
}

/// Restes de programmes désinstallés. Lecture seule ; la liste est gardée pour valider la suppression.
#[tauri::command]
async fn find_leftovers(state: State<'_, ScanState>) -> Result<Vec<leftovers::Leftover>, String> {
    let list = tauri::async_runtime::spawn_blocking(|| leftovers::find(&programs::list())).await.map_err(|e| e.to_string())?;
    *state.leftovers.lock().unwrap() = list.clone();
    Ok(list)
}

/// Restes d'un programme que Kleaner vient de désinstaller (id connu côté Rust, programme absent de la liste).
/// Gardés à part (une nouvelle recherche générale ne les efface pas) pour que `trash_leftovers` les accepte.
#[tauri::command]
async fn find_leftovers_for(id: String, state: State<'_, ScanState>) -> Result<Vec<leftovers::Leftover>, String> {
    let gone = state.uninstalled.lock().unwrap().iter().find(|p| p.id == id).cloned().ok_or("Refused: not uninstalled by Kleaner")?;
    let found = tauri::async_runtime::spawn_blocking(move || {
        let installed = programs::list();
        if installed.iter().any(|p| p.id == gone.id) {
            return Err("Refused: still installed".to_string());
        }
        Ok(leftovers::find_for(&gone, &installed))
    })
    .await
    .map_err(|e| e.to_string())??;
    let mut known = state.leftovers_for.lock().unwrap();
    known.retain(|l| !found.iter().any(|f| f.path == l.path));
    known.extend(found.iter().cloned());
    Ok(found)
}

/// Envoie à la Corbeille des restes trouvés par la dernière recherche (et seulement ceux-là).
#[tauri::command]
async fn trash_leftovers(paths: Vec<String>, state: State<'_, ScanState>) -> Result<actions::ActionReport, String> {
    let mut known = state.leftovers.lock().unwrap().clone();
    known.extend(state.leftovers_for.lock().unwrap().iter().cloned());
    let mut sizes = Vec::new();
    for p in &paths {
        match known.iter().find(|l| &l.path == p) {
            Some(l) if l.trashable => sizes.push(l.size),
            Some(_) => return Err(format!("Refused: {p} needs admin rights, delete it from Explorer")),
            None => return Err(format!("Refused: {p} was not found by the last search")),
        }
    }
    let dirs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    tauri::async_runtime::spawn_blocking(move || actions::trash_dirs(&dirs, &guard::Protected::from_env(), &journal::data_dir(), &sizes))
        .await
        .map_err(|e| e.to_string())?
}

fn home() -> Result<PathBuf, String> {
    std::env::var_os("USERPROFILE").map(PathBuf::from).ok_or_else(|| "USERPROFILE not set".to_string())
}

#[derive(Serialize, Clone)]
struct MoveProgress {
    done: u64,
    total: u64,
}

/// Ce que donnerait le déplacement d'un gros dossier de la dernière analyse vers un autre disque. Lecture seule.
#[tauri::command]
async fn plan_move(path: String, state: State<'_, ScanState>) -> Result<mover::Plan, String> {
    check_known(std::slice::from_ref(&path), &state.dirs.lock().unwrap())?;
    let home = home()?;
    tauri::async_runtime::spawn_blocking(move || mover::plan(Path::new(&path), &home, &programs::list())).await.map_err(|e| e.to_string())?
}

/// Déplace le dossier vers le disque `root` : copie vérifiée, puis retrait de l'original. Événements `move-progress`.
#[tauri::command]
async fn move_folder(app: tauri::AppHandle, path: String, root: String, state: State<'_, ScanState>) -> Result<(actions::ActionReport, String), String> {
    check_known(std::slice::from_ref(&path), &state.dirs.lock().unwrap())?;
    let home = home()?;
    state.move_cancel.store(false, Relaxed);
    let cancel = state.move_cancel.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let progress = |done, total| {
            let _ = app.emit("move-progress", MoveProgress { done, total });
        };
        mover::move_folder(Path::new(&path), &root, &home, &programs::list(), &journal::data_dir(), &cancel, &progress)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn cancel_move(state: State<ScanState>) {
    state.move_cancel.store(true, Relaxed);
}

/// Remet à sa place un dossier déplacé par Kleaner (Journal). Seulement un déplacement réussi du journal, pas déjà annulé.
#[tauri::command]
async fn move_back(app: tauri::AppHandle, original: String, moved: String, state: State<'_, ScanState>) -> Result<actions::ActionReport, String> {
    let entries = journal::read_last(&journal::data_dir(), usize::MAX).map_err(|e| e.to_string())?;
    let pair = [original.clone(), moved.clone()];
    let back = [moved.clone(), original.clone()];
    let moved_at = entries.iter().filter(|e| e.action == "move" && e.error.is_none() && e.paths == pair).map(|e| e.ts).max();
    let Some(ts) = moved_at else { return Err("Refused: this move is not in the journal".into()) };
    if entries.iter().any(|e| e.action == "move-back" && e.error.is_none() && e.paths == back && e.ts >= ts) {
        return Err("Refused: already moved back".into());
    }
    state.move_cancel.store(false, Relaxed);
    let cancel = state.move_cancel.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let progress = |done, total| {
            let _ = app.emit("move-progress", MoveProgress { done, total });
        };
        mover::move_back(Path::new(&original), Path::new(&moved), &journal::data_dir(), &cancel, &progress)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Déplacements que Kleaner n'a pas pu finir (arrêt brutal, coupure). Lecture seule.
#[tauri::command]
async fn interrupted_moves(state: State<'_, ScanState>) -> Result<Vec<mover::Interrupted>, String> {
    let home = home()?;
    let list = tauri::async_runtime::spawn_blocking(move || {
        journal::read_last(&journal::data_dir(), usize::MAX).map(|entries| mover::interrupted(&entries, &home))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    *state.interrupted.lock().unwrap() = list.iter().map(|i| i.parked.clone()).collect();
    Ok(list)
}

/// Répare un déplacement interrompu de la dernière liste : original remis, ou déplacement terminé (voir `mover::recover`).
#[tauri::command]
async fn recover_move(parked: String, state: State<'_, ScanState>) -> Result<String, String> {
    check_known(std::slice::from_ref(&parked), &state.interrupted.lock().unwrap())?;
    let home = home()?;
    tauri::async_runtime::spawn_blocking(move || {
        let dir = journal::data_dir();
        // Relu au moment d'agir : le journal et le disque ont pu changer depuis la liste.
        let entries = journal::read_last(&dir, usize::MAX).map_err(|e| e.to_string())?;
        let item = mover::interrupted(&entries, &home).into_iter().find(|i| i.parked == parked).ok_or("Refused: this move is no longer interrupted")?;
        mover::recover(&item, &dir).map(str::to_string)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Remet à leur place des éléments que Kleaner a envoyés à la Corbeille.
#[tauri::command]
async fn restore_trashed(paths: Vec<String>) -> Result<actions::ActionReport, String> {
    tauri::async_runtime::spawn_blocking(move || actions::restore_from_trash(&paths, &journal::data_dir()))
        .await
        .map_err(|e| e.to_string())?
}

/// Prépare un rapport de bug (fichier local) ; l'interface ouvre ensuite GitHub dans le navigateur.
#[tauri::command]
fn bug_report() -> Result<String, String> {
    actions::bug_report(app_version(), &journal::data_dir()).map(|p| p.display().to_string())
}

#[tauri::command]
fn onedrive_roots() -> Vec<String> {
    onedrive::roots().iter().map(|p| p.display().to_string()).collect()
}

#[tauri::command]
async fn onedrive_files(state: State<'_, ScanState>) -> Result<Vec<onedrive::CloudFile>, String> {
    let list = tauri::async_runtime::spawn_blocking(onedrive::local_files).await.map_err(|e| e.to_string())?;
    *state.cloud.lock().unwrap() = list.iter().map(|f| f.path.clone()).collect();
    Ok(list)
}

/// « Libérer de l'espace » OneDrive, seulement pour des fichiers de la dernière liste.
#[tauri::command]
async fn onedrive_free(paths: Vec<String>, state: State<'_, ScanState>) -> Result<actions::ActionReport, String> {
    check_known(&paths, &state.cloud.lock().unwrap())?;
    let files: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let (n, bytes) = tauri::async_runtime::spawn_blocking(move || onedrive::free_up(&files, &journal::data_dir()))
        .await
        .map_err(|e| e.to_string())??;
    Ok(actions::ActionReport { files: n, bytes, ..Default::default() })
}

#[tauri::command]
async fn system_info() -> Result<system::SystemInfo, String> {
    tauri::async_runtime::spawn_blocking(system::info).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn windows_updates() -> Result<system::WinUpdateStatus, String> {
    tauri::async_runtime::spawn_blocking(system::windows_updates).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn open_windows_update() -> Result<(), String> {
    system::open_windows_update()
}

#[tauri::command]
async fn app_updates(state: State<'_, ScanState>) -> Result<Vec<system::AppUpdate>, String> {
    let list = tauri::async_runtime::spawn_blocking(system::app_updates).await.map_err(|e| e.to_string())??;
    // Les applis qui se mettent à jour toutes seules ne passent jamais par winget.
    *state.apps.lock().unwrap() = list.iter().filter(|a| !a.self_update).map(|a| a.id.clone()).collect();
    Ok(list)
}

/// Met à jour des applications avec winget ; seulement des identifiants de la dernière liste.
#[tauri::command]
async fn upgrade_apps(ids: Vec<String>, state: State<'_, ScanState>) -> Result<(u64, String), String> {
    check_known(&ids, &state.apps.lock().unwrap())?;
    tauri::async_runtime::spawn_blocking(move || system::upgrade_apps(&ids, &journal::data_dir()))
        .await
        .map_err(|e| e.to_string())?
}

/// Programmes lancés au démarrage de Windows. La liste est gardée pour valider les changements.
#[tauri::command]
async fn list_startup(state: State<'_, ScanState>) -> Result<startup::StartupView, String> {
    let view = tauri::async_runtime::spawn_blocking(startup::list).await.map_err(|e| e.to_string())?;
    *state.startup.lock().unwrap() = view.items.iter().filter(|i| i.can_toggle).map(|i| i.id.clone()).collect();
    Ok(view)
}

/// Active ou désactive un élément de la dernière liste (réversible, écrit au journal).
#[tauri::command]
async fn set_startup(id: String, enabled: bool, state: State<'_, ScanState>) -> Result<(), String> {
    check_known(std::slice::from_ref(&id), &state.startup.lock().unwrap())?;
    tauri::async_runtime::spawn_blocking(move || startup::set_enabled(&id, enabled, &journal::data_dir()))
        .await
        .map_err(|e| e.to_string())?
}

/// Conseils sur des règles simples (installeurs, archives extraites, jeux Steam). Lecture seule.
#[tauri::command]
async fn find_advice(state: State<'_, ScanState>) -> Result<Vec<advice::Advice>, String> {
    let list = tauri::async_runtime::spawn_blocking(advice::find).await.map_err(|e| e.to_string())?;
    *state.advice_files.lock().unwrap() = list.iter().filter(|a| a.kind != "game").map(|a| a.path.clone()).collect();
    *state.advice_games.lock().unwrap() = list.iter().filter_map(|a| a.app_id).collect();
    Ok(list)
}

/// Envoie à la Corbeille des installeurs ou archives du dernier conseil (et seulement ceux-là).
#[tauri::command]
async fn trash_advice(paths: Vec<String>, state: State<'_, ScanState>) -> Result<actions::ActionReport, String> {
    check_known(&paths, &state.advice_files.lock().unwrap())?;
    let files: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).filter(|p| p.symlink_metadata().is_ok()).collect();
    if files.is_empty() {
        return Ok(actions::ActionReport { files: 0, bytes: 0, ..Default::default() });
    }
    let protected = guard::Protected::from_env();
    tauri::async_runtime::spawn_blocking(move || actions::trash_files(&files, &protected, &journal::data_dir()))
        .await
        .map_err(|e| e.to_string())?
}

/// Ouvre la désinstallation de Steam pour un jeu du dernier conseil : Steam demande confirmation et fait le travail.
#[tauri::command]
fn uninstall_steam_game(app_id: u32, state: State<'_, ScanState>) -> Result<(), String> {
    if !state.advice_games.lock().unwrap().contains(&app_id) {
        return Err(format!("Refused: game {app_id} was not in the last list"));
    }
    system::open_uri(&format!("steam://uninstall/{app_id}"))
}

/// Raccourcis dont la cible n'existe plus. Lecture seule.
#[tauri::command]
async fn find_shortcuts(state: State<'_, ScanState>) -> Result<Vec<shortcuts::BrokenShortcut>, String> {
    let list = tauri::async_runtime::spawn_blocking(shortcuts::find).await.map_err(|e| e.to_string())??;
    *state.shortcuts.lock().unwrap() = list.iter().map(|s| s.path.clone()).collect();
    Ok(list)
}

/// Envoie à la Corbeille des raccourcis trouvés par la dernière recherche (et seulement ceux-là).
#[tauri::command]
async fn trash_shortcuts(paths: Vec<String>, state: State<'_, ScanState>) -> Result<actions::ActionReport, String> {
    check_known(&paths, &state.shortcuts.lock().unwrap())?;
    if let Some(p) = paths.iter().find(|p| !p.to_lowercase().ends_with(".lnk")) {
        return Err(format!("Refused: {p} is not a shortcut"));
    }
    // Déjà disparu depuis la recherche (désinstallé entre-temps) : rien à faire pour lui.
    let files: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).filter(|p| p.symlink_metadata().is_ok()).collect();
    if files.is_empty() {
        return Ok(actions::ActionReport { files: 0, bytes: 0, ..Default::default() });
    }
    // Le menu Démarrer commun est dans ProgramData (protégé) : ses raccourcis restent autorisés (admin).
    let mut protected = guard::Protected::from_env();
    if let Some(pd) = std::env::var_os("ProgramData") {
        protected = protected.allow(&PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu"));
    }
    tauri::async_runtime::spawn_blocking(move || actions::trash_files(&files, &protected, &journal::data_dir()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn health_report() -> Result<health::HealthReport, String> {
    tauri::async_runtime::spawn_blocking(health::report).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn health_dism() -> Result<health::HealthItem, String> {
    tauri::async_runtime::spawn_blocking(health::dism_check).await.map_err(|e| e.to_string())?
}

/// Ouvre un écran de Windows connu (liste fermée dans `health::PAGES`).
#[tauri::command]
fn open_system_page(uri: String) -> Result<(), String> {
    if !health::PAGES.contains(&uri.as_str()) {
        return Err(format!("Refused: {uri}"));
    }
    system::open_uri(&uri)
}

/// Entrées « Programmes » sans désinstalleur ni dossier. Lecture seule.
#[tauri::command]
async fn find_ghosts(state: State<'_, ScanState>) -> Result<Vec<programs::Ghost>, String> {
    let list = tauri::async_runtime::spawn_blocking(programs::ghosts).await.map_err(|e| e.to_string())?;
    *state.ghosts.lock().unwrap() = list.iter().map(|g| g.id.clone()).collect();
    Ok(list)
}

/// Supprime des entrées fantômes de la dernière recherche, après sauvegarde `.reg`. Renvoie le nombre supprimé.
#[tauri::command]
async fn remove_ghosts(ids: Vec<String>, state: State<'_, ScanState>) -> Result<u64, String> {
    check_known(&ids, &state.ghosts.lock().unwrap())?;
    tauri::async_runtime::spawn_blocking(move || {
        let (dir, backups) = (journal::data_dir(), journal::data_dir().join("backups"));
        let mut done = 0;
        for id in &ids {
            programs::remove_ghost(id, &backups, &dir)?;
            done += 1;
        }
        Ok(done)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Applis préinstallées retirables (liste fermée). Lecture seule.
#[tauri::command]
async fn find_preinstalled(state: State<'_, ScanState>) -> Result<Vec<debloat::App>, String> {
    let list = tauri::async_runtime::spawn_blocking(debloat::list).await.map_err(|e| e.to_string())??;
    *state.preinstalled.lock().unwrap() = list.iter().map(|a| a.id.clone()).collect();
    Ok(list)
}

/// Retire pour l'utilisateur courant des applis de la dernière liste (et seulement celles-là).
#[tauri::command]
async fn remove_preinstalled(ids: Vec<String>, state: State<'_, ScanState>) -> Result<Vec<debloat::Removed>, String> {
    check_known(&ids, &state.preinstalled.lock().unwrap())?;
    tauri::async_runtime::spawn_blocking(move || debloat::remove(&ids, &journal::data_dir())).await.map_err(|e| e.to_string())
}

/// Page du Store d'une appli de la liste fermée, pour la réinstaller (elle n'est plus dans la dernière recherche une fois retirée).
#[tauri::command]
fn open_store_page(family: String) -> Result<(), String> {
    system::open_uri(&debloat::store_uri(&family).ok_or("Refused: not a package family")?)
}

/// Remet une entrée supprimée par Kleaner, depuis sa sauvegarde `.reg`.
#[tauri::command]
async fn restore_ghost(file: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = journal::data_dir();
        programs::restore_ghost(&file, &dir.join("backups"), &dir)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Fermeture demandée pendant un nettoyage (Quitter, relance en admin, mise à jour, fenêtre fermée) : la suppression
/// s'arrête et écrit sa ligne au journal, puis Kleaner se ferme. Renvoie `true` si la fermeture doit attendre.
/// Une commande Windows en cours (DISM) ne s'arrête pas : on ne l'attend pas plus de 5 secondes.
fn quit_after_cleaning(app: &tauri::AppHandle, code: i32) -> bool {
    use std::sync::TryLockError::WouldBlock;
    if !matches!(catalog::CLEANING.try_lock(), Err(WouldBlock)) || catalog::QUITTING.swap(true, Relaxed) {
        return false;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end && matches!(catalog::CLEANING.try_lock(), Err(WouldBlock)) {
            std::thread::sleep(Duration::from_millis(50));
        }
        app.exit(code);
    });
    true
}

/// Sans WebView2 (exe portable sur un PC qui ne l'a pas), Tauri affiche une erreur en anglais et s'arrête.
/// On prévient avant, dans la langue de Windows, et on propose l'installateur officiel de Microsoft.
fn webview2_missing() {
    use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
    use windows_sys::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONERROR, MB_SETFOREGROUND, MB_YESNO, MessageBoxW};
    let text = match unsafe { GetUserDefaultUILanguage() } & 0x3ff {
        0x0c => "Kleaner a besoin de Microsoft WebView2, qui n'est pas installé sur ce PC.\n\nTélécharger WebView2 maintenant ? (installateur officiel de Microsoft, gratuit)\n\nAutre solution : installer Kleaner avec kleaner-setup.exe, qui ajoute WebView2 tout seul.",
        0x0a => "Kleaner necesita Microsoft WebView2, que no está instalado en este PC.\n\n¿Descargar WebView2 ahora? (instalador oficial de Microsoft, gratuito)\n\nOtra opción: instalar Kleaner con kleaner-setup.exe, que añade WebView2 por sí solo.",
        0x07 => "Kleaner braucht Microsoft WebView2, das auf diesem PC nicht installiert ist.\n\nWebView2 jetzt herunterladen? (offizieller, kostenloser Installer von Microsoft)\n\nAlternativ: Kleaner mit kleaner-setup.exe installieren, das WebView2 selbst hinzufügt.",
        0x10 => "Kleaner ha bisogno di Microsoft WebView2, che non è installato su questo PC.\n\nScaricare WebView2 ora? (programma di installazione ufficiale di Microsoft, gratuito)\n\nIn alternativa: installa Kleaner con kleaner-setup.exe, che aggiunge WebView2 da solo.",
        0x16 => "O Kleaner precisa do Microsoft WebView2, que não está instalado neste PC.\n\nBaixar o WebView2 agora? (instalador oficial da Microsoft, gratuito)\n\nOutra opção: instalar o Kleaner com kleaner-setup.exe, que adiciona o WebView2 sozinho.",
        0x19 => "Для работы Kleaner нужен Microsoft WebView2, но он не установлен на этом компьютере.\n\nСкачать WebView2 сейчас? (официальный бесплатный установщик Microsoft)\n\nИли установите Kleaner через kleaner-setup.exe: он сам добавит WebView2.",
        0x04 => "Kleaner 需要 Microsoft WebView2，但此电脑上没有安装。\n\n现在下载 WebView2 吗？（Microsoft 官方免费安装程序）\n\n也可以用 kleaner-setup.exe 安装 Kleaner，它会自动添加 WebView2。",
        _ => "Kleaner needs Microsoft WebView2, which is not installed on this PC.\n\nDownload WebView2 now? (free, official Microsoft installer)\n\nOr install Kleaner with kleaner-setup.exe, which adds WebView2 by itself.",
    };
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let answer = unsafe { MessageBoxW(std::ptr::null_mut(), w(text).as_ptr(), w("Kleaner").as_ptr(), MB_YESNO | MB_ICONERROR | MB_SETFOREGROUND) };
    if answer == IDYES {
        // Installateur « Evergreen Bootstrapper » de Microsoft, ouvert dans le navigateur.
        let _ = system::open_uri("https://go.microsoft.com/fwlink/p/?LinkId=2124703");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Windows cherche aussi les programmes dans le dossier courant (souvent Téléchargements pour l'exe portable).
    let _ = std::env::set_current_dir(system::system32());
    if !elevation::single_instance() {
        return;
    }
    if tauri::webview_version().is_err() {
        webview2_missing();
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .manage(ScanState::default())
        .setup(|app| {
            // Kleaner relancé alors qu'il tourne déjà (même caché près de l'horloge, même en admin) : on montre la fenêtre.
            let handle = app.handle().clone();
            elevation::listen_show(move || tray::show(&handle));
            // Exe portable : une ancienne tâche de démarrage admin redevient une tâche sans droits admin.
            std::thread::spawn(|| autostart::downgrade_portable(&journal::data_dir()));
            // Lancé par la tâche de démarrage : icône près de l'horloge, aucune fenêtre chargée.
            let minimized = std::env::args().any(|a| a == autostart::MINIMIZED_ARG) || store::launched_at_startup();
            tray::start(app.handle(), minimized)?;
            tasks::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            read_journal,
            freed_total,
            is_installed,
            is_store,
            install_update,
            remove_kleaner_data,
            start_scan,
            cancel_scan,
            move_to_trash,
            list_cleaners,
            estimate_cleaners,
            run_cleaners,
            cancel_action,
            relaunch_admin,
            mica,
            autostart_enabled,
            set_autostart,
            monthly_reminder,
            set_monthly_reminder,
            create_restore_point,
            list_programs,
            uninstall_program,
            save_report,
            program_sizes,
            is_elevated,
            preview_media,
            open_media,
            explain_paths,
            list_drives,
            find_duplicates,
            cancel_duplicates,
            delete_artifacts,
            preview_cleaners,
            find_leftovers,
            find_leftovers_for,
            plan_move,
            move_folder,
            cancel_move,
            move_back,
            interrupted_moves,
            recover_move,
            trash_leftovers,
            restore_trashed,
            bug_report,
            onedrive_roots,
            onedrive_files,
            onedrive_free,
            system_info,
            windows_updates,
            open_windows_update,
            app_updates,
            upgrade_apps,
            list_startup,
            set_startup,
            find_advice,
            trash_advice,
            uninstall_steam_game,
            find_shortcuts,
            trash_shortcuts,
            health_report,
            health_dism,
            open_system_page,
            find_ghosts,
            remove_ghosts,
            find_preinstalled,
            remove_preinstalled,
            open_store_page,
            restore_ghost,
            list_tasks,
            task_choices,
            save_task,
            enable_task,
            delete_task,
            pause_tasks,
            run_task,
            preview_task,
            export_tasks,
            pick_tasks,
            check_import,
            import_tasks,
            autostart_broken
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| {
            // Dernière fenêtre fermée (pas « Quitter », qui a un code) : Kleaner continue s'il a une raison de rester.
            if let tauri::RunEvent::ExitRequested { code, api, .. } = event
                && ((code.is_none() && tray::stays(app)) || quit_after_cleaning(app, code.unwrap_or(0)))
            {
                api.prevent_exit();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn only_items_of_the_last_list_are_accepted() {
        let known = v(&[r"C:\a", r"C:\b"]);
        assert!(check_known(&v(&[r"C:\a"]), &known).is_ok());
        assert!(check_known(&v(&[r"C:\a", r"C:\Windows\x"]), &known).is_err(), "un chemin libre fait tout refuser");
        assert!(check_known(&v(&[r"C:\a"]), &[]).is_err(), "liste vide : rien n'est accepté");
    }

    use tauri::async_runtime::block_on;

    /// L'état que Tauri donne aux commandes. Sa fausse appli (`tauri::test`) ne démarre pas dans un test : il manque
    /// à l'exe de test le manifeste de Windows. `State` n'est qu'une référence, d'où ce passage direct.
    fn state(s: &ScanState) -> State<'_, ScanState> {
        unsafe { std::mem::transmute::<&ScanState, State<'_, ScanState>>(s) }
    }

    fn refused<T>(what: &str, r: Result<T, String>) {
        match r {
            Err(e) => assert!(e.starts_with("Refused"), "{what} : {e}"),
            Ok(_) => panic!("{what} : accepté"),
        }
    }

    /// Chaque commande qui supprime ou modifie, appelée avec un vrai fichier que Kleaner n'a jamais listé.
    #[test]
    fn nothing_is_touched_without_a_previous_list() {
        let kept = ScanState::default();
        let s = || state(&kept);
        let file = std::env::temp_dir().join(format!("kleaner-free-path-{}.lnk", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        let path = file.display().to_string();
        let one = || vec![path.clone()];
        refused("move_to_trash", block_on(move_to_trash(one(), s())));
        refused("trash_leftovers", block_on(trash_leftovers(one(), s())));
        refused("trash_shortcuts", block_on(trash_shortcuts(one(), s())));
        refused("trash_advice", block_on(trash_advice(one(), s())));
        refused("onedrive_free", block_on(onedrive_free(one(), s())));
        refused("plan_move", block_on(plan_move(path.clone(), s())));
        refused("recover_move", block_on(recover_move(path.clone(), s())));
        refused("remove_ghosts", block_on(remove_ghosts(v(&[r"HKCU\App"]), s())));
        refused("remove_preinstalled", block_on(remove_preinstalled(v(&["Microsoft.BingWeather_1"]), s())));
        refused("upgrade_apps", block_on(upgrade_apps(v(&["Git.Git"]), s())));
        refused("set_startup", block_on(set_startup("reg|HKCU|App".into(), false, s())));
        refused("find_leftovers_for", block_on(find_leftovers_for(r"HKCU\App".into(), s())));
        refused("uninstall_steam_game", uninstall_steam_game(10, s()));
        refused("open_system_page", open_system_page("file:///C:/Windows/System32/calc.exe".into()));
        refused("open_store_page", open_store_page("Microsoft.WindowsStore_8wekyb3d8bbwe".into()));
        assert!(uninstall_program("n'importe quoi".into(), s()).is_err());
        assert!(block_on(restore_ghost(path.clone())).is_err());
        assert!(file.exists(), "toujours là");
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn listed_items_still_have_their_own_rules() {
        let kept = ScanState::default();
        let s = || state(&kept);
        let gone = std::env::temp_dir().join("kleaner-already-gone.lnk").display().to_string();
        // Disparu depuis la liste : rien à faire, pas une erreur.
        *s().trashable.lock().unwrap() = vec![gone.clone()];
        *s().shortcuts.lock().unwrap() = v(&[&gone, r"C:\x\note.txt"]);
        *s().advice_files.lock().unwrap() = vec![gone.clone()];
        assert_eq!(block_on(move_to_trash(vec![gone.clone()], s())).unwrap().files, 0);
        assert_eq!(block_on(trash_shortcuts(vec![gone.clone()], s())).unwrap().files, 0);
        assert_eq!(block_on(trash_advice(vec![gone.clone()], s())).unwrap().files, 0);
        refused("pas un raccourci", block_on(trash_shortcuts(v(&[r"C:\x\note.txt"]), s())));
        // Program Files : signalé, jamais envoyé à la Corbeille par Kleaner.
        *s().leftovers.lock().unwrap() = vec![leftovers::Leftover {
            path: gone.clone(),
            name: "x".into(),
            place: leftovers::Place::ProgramFiles,
            size: 1,
            modified: 0,
            trashable: false,
            warning: None,
        }];
        refused("reste signalé seulement", block_on(trash_leftovers(vec![gone], s())));
    }

    /// Toute commande déclarée est vraiment branchée, et l'inverse : une commande oubliée échouerait seulement au clic.
    #[test]
    fn every_command_is_registered_and_used() {
        let src = include_str!("lib.rs");
        let code = &src[..src.find("#[cfg(test)]").unwrap()];
        let declared: std::collections::BTreeSet<&str> = code
            .split("#[tauri::command]")
            .skip(1)
            .filter_map(|c| c.lines().find_map(|l| l.trim_start_matches("async ").strip_prefix("fn ")).and_then(|l| l.split(['(', '<']).next()))
            .collect();
        let list = code.split("generate_handler![").nth(1).unwrap().split(']').next().unwrap();
        let registered: std::collections::BTreeSet<&str> = list.split(',').map(str::trim).filter(|n| !n.is_empty()).collect();
        assert!(declared.len() > 60);
        assert_eq!(declared, registered);
        let api = include_str!("../../src/lib/api.ts");
        for name in declared {
            assert!(api.contains(&format!("\"{name}\"")), "{name} n'est pas appelée par l'interface");
        }
    }

    #[test]
    fn read_only_commands_answer() {
        let kept = ScanState::default();
        let s = || state(&kept);
        assert!(list_cleaners().cleaners.len() > 100);
        assert!(!is_installed() && !is_store() && !mica());
        assert!(block_on(list_drives()).unwrap().iter().any(|d| d.total > 0));
        assert_eq!(block_on(explain_paths(v(&[r"C:\Windows"]))).unwrap().len(), 1);
        assert!(block_on(find_shortcuts(s())).is_ok() && block_on(find_ghosts(s())).is_ok() && block_on(find_advice(s())).is_ok());
        assert!(block_on(list_startup(s())).unwrap().items.iter().all(|i| i.can_toggle == s().startup.lock().unwrap().contains(&i.id)));
        assert!(task_choices_are_safe());
        assert!(check_import("{}".into()).is_err());
        assert!(open_media(r"C:\Windows\System32\cmd.exe".into()).is_err(), "seulement une photo ou une vidéo");
        cancel_scan(s());
        cancel_duplicates(s());
        cancel_move(s());
        let st = s();
        assert!(st.cancel.load(Relaxed) && st.dup_cancel.load(Relaxed) && st.move_cancel.load(Relaxed));
    }

    fn task_choices_are_safe() -> bool {
        let json = serde_json::to_value(task_choices()).unwrap();
        let ids: Vec<&str> = json["allowed"].as_array().unwrap().iter().filter_map(|x| x.as_str()).collect();
        ids.contains(&"user-temp") && !ids.contains(&"windows-old") && !ids.contains(&"dev-maven")
    }

    #[test]
    fn a_duplicate_group_never_loses_its_last_copy() {
        let dir = std::env::temp_dir().join(format!("kleaner-copies-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.jpg"), dir.join("b.jpg"));
        std::fs::write(&a, b"x").unwrap();
        std::fs::write(&b, b"x").unwrap();
        let (a, b) = (a.display().to_string(), b.display().to_string());
        let groups = vec![vec![a.clone(), b.clone()]];
        assert!(keeps_a_copy(std::slice::from_ref(&b), &groups).is_ok());
        assert!(keeps_a_copy(&[a.clone(), b.clone()], &groups).is_err());
        std::fs::remove_file(&a).unwrap();
        assert!(keeps_a_copy(std::slice::from_ref(&b), &groups).is_err(), "la copie gardée a disparu entre-temps");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
