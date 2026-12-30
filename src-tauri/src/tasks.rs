//! Tâches de nettoyage automatiques : quoi (des identifiants du catalogue), quand, et des options.
//! Le moteur tourne dans Kleaner (près de l'horloge), sans Planificateur Windows.
//! `tasks.json` peut être modifié par n'importe quel programme de l'utilisateur, et un fichier importé vient d'ailleurs :
//! il ne contient que des identifiants, jamais de chemin ni de commande, et chacun est revérifié à chaque passage (`check`).

use crate::catalog::{self, CleanReport, Cleaner, Level, Mode};
use crate::{journal, tray, updater};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

/// Version du format des fichiers `*.kleaner.json`.
const FORMAT: u32 = 1;
const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;
/// Appli ouverte, batterie, jeu : nouvel essai au bout de 15 minutes.
const RETRY: u64 = 15 * 60;
/// Heure fixe sans rattrapage : au-delà de 10 minutes de retard, le passage est manqué.
const LATE: u64 = 10 * 60;
const MAX_FAILURES: u32 = 3;
/// Un nettoyage communautaire ne touche jamais aux fichiers de moins de 24 heures.
const COMMUNITY_HOURS: u64 = 24;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Task {
    pub name: String,
    pub clean: Vec<String>,
    pub when: When,
    #[serde(default)]
    pub options: Options,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum When {
    /// À l'ouverture de session, après un délai.
    Startup {
        #[serde(default = "five")]
        delay_minutes: u32,
    },
    Every { every: u32, unit: Unit },
    Weekly {
        day: Day,
        /// « HH:MM », heure du PC.
        time: String,
        #[serde(default = "yes")]
        catch_up: bool,
    },
    /// Quand une de ces applis se ferme (noms de processus du champ `close` du catalogue).
    Close { apps: Vec<String> },
}

fn five() -> u32 {
    5
}
fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Hours,
    Days,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Day {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Options {
    /// Garder les fichiers modifiés il y a moins de X jours.
    pub min_age_days: u32,
    /// Corbeille : seulement ce qui a été jeté il y a plus de X jours ; 0 = tout vider.
    pub recycle_bin_min_age_days: u32,
    pub min_free_mb: u64,
    pub skip_on_battery: bool,
    pub skip_during_game: bool,
    pub notify: Notify,
}

impl Default for Options {
    fn default() -> Self {
        Self { min_age_days: 7, recycle_bin_min_age_days: 30, min_free_mb: 100, skip_on_battery: true, skip_during_game: true, notify: Notify::IfFreed }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Notify {
    Always,
    IfFreed,
    OnError,
    Never,
}

/// Résultat du dernier passage. `detail` : raison d'un passage sauté (`close:Chrome.exe`, `battery`, `game`, `admin`, `min`) ou erreur.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Last {
    pub ts: u64,
    pub files: u64,
    pub bytes: u64,
    pub result: Outcome,
    pub detail: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    #[default]
    Ok,
    Skipped,
    Error,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
struct State {
    /// Dernier passage prévu déjà traité (ou activation) : le suivant se compte à partir de là.
    since: u64,
    last: Option<Last>,
    total_bytes: u64,
    failures: u32,
    /// Nettoyages à réessayer (appli encore ouverte, batterie, jeu), à partir de `retry_at`.
    pending: Vec<String>,
    retry_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Stored {
    id: u32,
    enabled: bool,
    task: Task,
    #[serde(default)]
    state: State,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Config {
    kleaner: u32,
    #[serde(default)]
    paused: bool,
    #[serde(default)]
    tasks: Vec<Stored>,
}

impl Default for Config {
    fn default() -> Self {
        Self { kleaner: FORMAT, paused: false, tasks: Vec::new() }
    }
}

/// Un fichier partagé : les tâches seulement, sans état ni réglage de l'appli.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Shared {
    kleaner: u32,
    tasks: Vec<Task>,
}

// --- Ce qu'une tâche a le droit de nettoyer ---

/// Pourquoi un identifiant est refusé dans une tâche.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Refusal {
    Unknown,
    Heavy,
    /// Demande l'avis de l'utilisateur (`ask`).
    Ask,
    /// Commande Windows (Windows Update, optimisation de livraison…) : elle ignore l'âge des fichiers et peut gêner un service.
    Manual,
    /// Droits admin : version installée dans Program Files seulement (l'exe portable peut être remplacé par n'importe quel programme).
    Admin,
}

const BIN: &str = "recycle-bin";

fn check_for(id: &str, installed: bool) -> Result<&'static Cleaner, Refusal> {
    let c = catalog::get(id).ok_or(Refusal::Unknown)?;
    if id == BIN {
        return Ok(c);
    }
    match c {
        c if c.level != Level::Safe => Err(Refusal::Heavy),
        c if c.ask => Err(Refusal::Ask),
        c if c.mode != Mode::Delete => Err(Refusal::Manual),
        c if c.admin && !installed => Err(Refusal::Admin),
        c => Ok(c),
    }
}

pub fn check(id: &str) -> Result<&'static Cleaner, Refusal> {
    check_for(id, updater::is_protected())
}

/// Le nettoyage du catalogue avec les options de la tâche : elles ne peuvent que garder plus de fichiers.
fn effective(c: &Cleaner, o: &Options) -> Cleaner {
    let mut c = c.clone();
    c.older_than_hours = if c.id == BIN {
        u64::from(o.recycle_bin_min_age_days) * 24
    } else {
        let community = if c.group == "community" { COMMUNITY_HOURS } else { 0 };
        c.older_than_hours.max(u64::from(o.min_age_days) * 24).max(community)
    };
    c
}

/// Applis reconnues pour « quand une appli se ferme ».
fn known_apps() -> Vec<String> {
    let mut apps: Vec<String> = catalog::all().iter().filter(|c| check(&c.id).is_ok()).flat_map(|c| c.close.iter().cloned()).collect();
    apps.sort_by_key(|a| a.to_lowercase());
    apps.dedup_by_key(|a| a.to_lowercase());
    apps
}

/// Remet la tâche au propre, ou dit ce qui ne va pas.
fn validate(mut t: Task) -> Result<Task, String> {
    t.name = t.name.trim().to_string();
    let mut seen = std::collections::HashSet::new();
    t.clean.retain(|id| seen.insert(id.clone()));
    if let Some((id, why)) = t.clean.iter().find_map(|id| check(id).err().map(|e| (id, e))) {
        return Err(format!("Refused in a task: {id} ({why:?})"));
    }
    check_rules(&t)?;
    Ok(t)
}

/// Nom, déclencheur et options dans les limites. Revu aussi à la lecture de `tasks.json` (voir `sane`).
fn check_rules(t: &Task) -> Result<(), String> {
    if t.name.trim().is_empty() || t.name.chars().count() > 80 || t.name.chars().any(char::is_control) {
        return Err("Task name: 1 to 80 characters".into());
    }
    if t.clean.is_empty() {
        return Err("Task without any cleanup".into());
    }
    match &t.when {
        When::Startup { delay_minutes } if *delay_minutes > 24 * 60 => return Err("Startup delay: 24 hours at most".into()),
        When::Every { every, .. } if !(1..=1000).contains(every) => return Err("Interval: 1 to 1000".into()),
        When::Weekly { time, .. } if minutes(time).is_none() => return Err(format!("Not a time: {time}")),
        When::Close { apps } => {
            let known = known_apps();
            if apps.is_empty() {
                return Err("No app chosen".into());
            }
            if let Some(a) = apps.iter().find(|a| !known.iter().any(|k| k.eq_ignore_ascii_case(a))) {
                return Err(format!("Unknown app: {a}"));
            }
        }
        _ => {}
    }
    if t.options.min_age_days > 3650 || t.options.recycle_bin_min_age_days > 3650 || t.options.min_free_mb > 1_000_000 {
        return Err("Option out of range".into());
    }
    Ok(())
}

/// « HH:MM » → minutes depuis minuit.
fn minutes(time: &str) -> Option<i64> {
    let (h, m) = time.split_once(':')?;
    let digits = |s: &str| s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(h) || !digits(m) {
        return None;
    }
    let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

// --- Heures ---

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

mod local {
    //! Heure du PC ↔ secondes Unix, changement d'heure compris. « Locale » : secondes comme si l'heure affichée était en UTC.
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime, TzSpecificLocalTimeToSystemTime};

    const EPOCH: i64 = 11_644_473_600;

    pub fn system(secs: i64) -> SYSTEMTIME {
        let t = ((secs + EPOCH) * 10_000_000) as u64;
        let ft = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
        let mut st = SYSTEMTIME::default();
        unsafe { FileTimeToSystemTime(&ft, &mut st) };
        st
    }

    pub fn from_filetime(t: i64) -> i64 {
        t / 10_000_000 - EPOCH
    }

    fn secs(st: &SYSTEMTIME) -> i64 {
        let mut ft = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        unsafe { SystemTimeToFileTime(st, &mut ft) };
        from_filetime(((ft.dwHighDateTime as i64) << 32) | ft.dwLowDateTime as i64)
    }

    pub fn from_unix(ts: u64) -> i64 {
        let mut out = SYSTEMTIME::default();
        unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &system(ts as i64), &mut out) };
        secs(&out)
    }

    pub fn to_unix(local: i64) -> u64 {
        let mut out = SYSTEMTIME::default();
        unsafe { TzSpecificLocalTimeToSystemTime(std::ptr::null(), &system(local), &mut out) };
        secs(&out).max(0) as u64
    }
}

/// Heure du PC, prête à afficher.
pub fn local_time(ts: u64) -> windows_sys::Win32::Foundation::SYSTEMTIME {
    local::system(local::from_unix(ts))
}

/// Prochain « jour à telle heure » strictement après `after`.
fn weekly_next(after: u64, day: Day, minutes: i64) -> u64 {
    let today = local::from_unix(after).div_euclid(DAY as i64);
    (0..=7)
        .map(|d| today + d)
        // Le 1er janvier 1970 était un jeudi ; lundi = 0.
        .filter(|d| (d + 3).rem_euclid(7) == day as i64)
        .map(|d| local::to_unix(d * DAY as i64 + minutes * 60))
        .find(|&t| t > after)
        .unwrap_or(after + 7 * DAY)
}

/// Ouverture de session Windows. Pas l'heure de démarrage du PC : avec le démarrage rapide, elle ne change pas d'un jour à l'autre.
fn logon() -> u64 {
    use windows_sys::Win32::System::RemoteDesktop::{WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOW, WTSQuerySessionInformationW, WTSSessionInfo};
    static LOGON: OnceLock<u64> = OnceLock::new();
    *LOGON.get_or_init(|| unsafe {
        let mut buffer = std::ptr::null_mut();
        let mut len = 0u32;
        if WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSSessionInfo, &mut buffer, &mut len) == 0 || buffer.is_null() {
            return started();
        }
        let time = if len as usize >= size_of::<WTSINFOW>() { (*buffer.cast::<WTSINFOW>()).LogonTime } else { 0 };
        WTSFreeMemory(buffer.cast());
        if time > 0 { local::from_filetime(time).max(0) as u64 } else { started() }
    })
}

/// Lancement de Kleaner (premier appel dans `start`).
fn started() -> u64 {
    static STARTED: OnceLock<u64> = OnceLock::new();
    *STARTED.get_or_init(now)
}

/// Prochain passage prévu par le calendrier de la tâche, passé s'il est dû. `None` : rien à attendre d'une horloge.
fn scheduled(when: &When, since: u64, now: u64, logon: u64, started: u64) -> Option<u64> {
    match when {
        When::Startup { delay_minutes } => (since < logon).then(|| logon.max(started) + u64::from(*delay_minutes) * 60),
        When::Every { every, unit } => Some(since + u64::from(*every) * if *unit == Unit::Hours { HOUR } else { DAY }),
        When::Weekly { day, time, catch_up } => {
            let m = minutes(time)?;
            let mut next = weekly_next(since, *day, m);
            // Sans rattrapage : les passages manqués sont oubliés.
            while !catch_up && next + LATE < now {
                next = weekly_next(next, *day, m);
            }
            Some(next)
        }
        When::Close { .. } => None,
    }
}

fn next_run(s: &Stored, now: u64) -> Option<u64> {
    if !s.enabled {
        return None;
    }
    let retry = (!s.state.pending.is_empty()).then_some(s.state.retry_at);
    [scheduled(&s.task.when, s.state.since, now, logon(), started()), retry].into_iter().flatten().min()
}

/// Applis surveillées qui viennent de se fermer. `seen` : applis vues ouvertes → tours d'absence.
/// Deux tours de suite sans le processus : une appli qui redémarre (mise à jour) ne compte pas.
fn closed(seen: &mut HashMap<String, u8>, list: &str, apps: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for app in apps {
        if !catalog::running_in(list, std::slice::from_ref(app)).is_empty() {
            seen.insert(app.clone(), 0);
        } else if let Some(n) = seen.get_mut(app) {
            *n += 1;
            if *n >= 2 {
                seen.remove(app);
                out.push(app.clone());
            }
        }
    }
    out
}

fn on_battery() -> bool {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) != 0 && s.ACLineStatus == 0 }
}

/// Jeu, vidéo ou présentation en plein écran, d'après Windows lui-même.
fn full_screen() -> bool {
    use windows_sys::Win32::UI::Shell::{QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
    let mut state = 0;
    unsafe { SHQueryUserNotificationState(&mut state) >= 0 && [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&state) }
}

// --- Fichier de tâches ---

fn file() -> PathBuf {
    journal::data_dir().join("tasks.json")
}

/// Le fichier a pu être modifié à la main : une tâche hors limites (« toutes les 0 heures ») est gardée mais coupée,
/// et une date dans le futur (horloge du PC corrigée depuis) ne repousse pas les passages pendant des années.
fn sane(mut c: Config, now: u64) -> Config {
    for s in &mut c.tasks {
        s.enabled &= check_rules(&s.task).is_ok();
        s.state.since = s.state.since.min(now);
        s.state.retry_at = s.state.retry_at.min(now + RETRY);
    }
    c
}

/// Fichier illisible : mis de côté (jamais écrasé), et aucune tâche ne tourne.
fn load(file: &Path) -> Config {
    // Bloqué un instant par un antivirus ou une sauvegarde : on insiste, sinon les tâches seraient oubliées.
    let read = || (0..10).find_map(|i| match std::fs::read(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            std::thread::sleep(Duration::from_millis(if i < 9 { 200 } else { 0 }));
            None
        }
        r => Some(r.ok()),
    });
    let text = match read() {
        Some(None) => return Config::default(),
        Some(Some(b)) => b,
        None => Vec::new(),
    };
    match serde_json::from_slice::<Config>(&text) {
        Ok(c) if c.kleaner == FORMAT => sane(c, now()),
        _ => {
            let _ = std::fs::rename(file, file.with_file_name(format!("tasks-unreadable-{}.json", now())));
            Config::default()
        }
    }
}

/// Écrit à côté puis renomme : une coupure ne laisse jamais un fichier à moitié écrit.
fn store(file: &Path, c: &Config) -> Result<(), String> {
    let text = serde_json::to_string_pretty(c).map_err(|e| e.to_string())?;
    let tmp = file.with_extension("json.tmp");
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, file)).map_err(|e| format!("Tasks not saved: {e}"))
}

fn config() -> MutexGuard<'static, Config> {
    static CONFIG: OnceLock<Mutex<Config>> = OnceLock::new();
    CONFIG.get_or_init(|| Mutex::new(load(&file()))).lock().unwrap_or_else(|e| e.into_inner())
}

/// Change les tâches, les enregistre, puis prévient la fenêtre et l'icône.
/// Enregistrement impossible : rien n'a changé.
fn change<T>(app: &AppHandle, f: impl FnOnce(&mut Config) -> Result<T, String>) -> Result<T, String> {
    let out = {
        let mut c = config();
        let mut next = c.clone();
        let out = f(&mut next)?;
        store(&file(), &next)?;
        *c = next;
        out
    };
    let _ = app.emit("tasks-changed", ());
    tray::refresh(app);
    Ok(out)
}

fn find(c: &mut Config, id: u32) -> Result<&mut Stored, String> {
    c.tasks.iter_mut().find(|s| s.id == id).ok_or_else(|| "Task not found".into())
}

pub fn any_enabled() -> bool {
    config().tasks.iter().any(|s| s.enabled)
}

pub fn paused() -> bool {
    config().paused
}

/// Prochaine tâche prévue à une heure connue : (nom, heure).
pub fn next() -> Option<(String, u64)> {
    next_in(&config(), now())
}

fn next_in(c: &Config, now: u64) -> Option<(String, u64)> {
    c.tasks.iter().filter_map(|s| next_run(s, now).map(|t| (s.task.name.clone(), t))).min_by_key(|(_, t)| *t)
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TaskView {
    id: u32,
    enabled: bool,
    task: Task,
    next_run: Option<u64>,
    last: Option<Last>,
    total_bytes: u64,
    /// Nettoyages qui ne sont plus autorisés (catalogue changé, fichier modifié à la main) : ils ne tournent pas.
    refused: Vec<Refused>,
}

#[derive(Serialize, Debug)]
pub struct Refused {
    id: String,
    why: Refusal,
}

#[derive(Serialize, Debug)]
pub struct TasksView {
    paused: bool,
    tasks: Vec<TaskView>,
}

fn refused(ids: &[String]) -> Vec<Refused> {
    ids.iter().filter_map(|id| check(id).err().map(|why| Refused { id: id.clone(), why })).collect()
}

pub fn view() -> TasksView {
    view_of(&config(), now())
}

fn view_of(c: &Config, now: u64) -> TasksView {
    TasksView {
        paused: c.paused,
        tasks: c
            .tasks
            .iter()
            .map(|s| TaskView {
                id: s.id,
                enabled: s.enabled,
                task: s.task.clone(),
                next_run: next_run(s, now),
                last: s.state.last.clone(),
                total_bytes: s.state.total_bytes,
                refused: refused(&s.task.clean),
            })
            .collect(),
    }
}

/// Ce que l'assistant peut proposer : identifiants autorisés et applis reconnues.
#[derive(Serialize, Debug)]
pub struct Choices {
    allowed: Vec<&'static str>,
    apps: Vec<String>,
}

pub fn choices() -> Choices {
    Choices { allowed: catalog::all().iter().filter(|c| check(&c.id).is_ok()).map(|c| c.id.as_str()).collect(), apps: known_apps() }
}

/// Crée (`id` absent) ou modifie une tâche. Modifier remet le calendrier à zéro, pas le total libéré.
pub fn save(app: &AppHandle, id: Option<u32>, task: Task, enabled: bool) -> Result<u32, String> {
    let task = validate(task)?;
    change(app, |c| put(c, id, task, enabled))
}

fn put(c: &mut Config, id: Option<u32>, task: Task, enabled: bool) -> Result<u32, String> {
    let Some(id) = id else { return Ok(add(c, task, enabled)) };
    let s = find(c, id)?;
    s.state = restarted(&mut s.state);
    s.task = task;
    s.enabled = enabled;
    Ok(id)
}

/// Calendrier compté à partir de maintenant ; le total libéré et le dernier passage restent.
fn restarted(s: &mut State) -> State {
    State { since: now(), total_bytes: s.total_bytes, last: s.last.take(), ..Default::default() }
}

fn add(c: &mut Config, task: Task, enabled: bool) -> u32 {
    let id = c.tasks.iter().map(|s| s.id).max().unwrap_or(0) + 1;
    c.tasks.push(Stored { id, enabled, task, state: State { since: now(), ..Default::default() } });
    id
}

pub fn enable(app: &AppHandle, id: u32, on: bool) -> Result<(), String> {
    change(app, |c| turn(c, id, on))
}

fn turn(c: &mut Config, id: u32, on: bool) -> Result<(), String> {
    let s = find(c, id)?;
    if on {
        // Tout est refusé (catalogue changé) : l'activer ne ferait rien.
        if s.task.clean.iter().all(|id| check(id).is_err()) {
            return Err("Refused: no cleanup of this task is allowed any more".into());
        }
        s.state = restarted(&mut s.state);
    }
    s.enabled = on;
    Ok(())
}

pub fn delete(app: &AppHandle, id: u32) -> Result<(), String> {
    change(app, |c| {
        find(c, id)?;
        c.tasks.retain(|s| s.id != id);
        Ok(())
    })
}

pub fn pause(app: &AppHandle, on: bool) -> Result<(), String> {
    change(app, |c| {
        c.paused = on;
        Ok(())
    })
}

/// Essai à blanc : chaque nettoyage de la tâche avec ses options, prêt pour `catalog::preview`.
pub fn cleaners_of(task: Task) -> Result<Vec<Cleaner>, String> {
    let task = validate(task)?;
    Ok(task.clean.iter().filter_map(|id| check(id).ok()).map(|c| effective(c, &task.options)).collect())
}

// --- Export et import ---

fn shared(tasks: Vec<Task>) -> Result<String, String> {
    serde_json::to_string_pretty(&Shared { kleaner: FORMAT, tasks }).map_err(|e| e.to_string())
}

pub fn export(ids: &[u32]) -> Result<String, String> {
    export_from(&config(), ids)
}

fn export_from(c: &Config, ids: &[u32]) -> Result<String, String> {
    let tasks: Vec<Task> = c.tasks.iter().filter(|s| ids.contains(&s.id)).map(|s| s.task.clone()).collect();
    if tasks.is_empty() { Err("No task to export".into()) } else { shared(tasks) }
}

#[derive(Serialize, Debug)]
pub struct ImportItem {
    name: String,
    /// Tâche sans ses identifiants refusés. Absente : rien d'importable (voir `refused` ou `error`).
    task: Option<Task>,
    refused: Vec<Refused>,
    error: Option<String>,
    /// Une tâche porte déjà ce nom.
    taken: bool,
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Lit un fichier partagé sans rien changer : ce qui serait ajouté, ce qui est refusé et pourquoi.
pub fn read_shared(text: &str) -> Result<Vec<ImportItem>, String> {
    if text.len() > 1_000_000 {
        return Err("Not a Kleaner tasks file (too big)".into());
    }
    let value: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("Not a Kleaner tasks file ({e})"))?;
    match value.get("kleaner").and_then(serde_json::Value::as_u64) {
        None => return Err("Not a Kleaner tasks file".into()),
        Some(v) if v > u64::from(FORMAT) => return Err("This file was made by a newer version of Kleaner".into()),
        _ => {}
    }
    let file: Shared = serde_json::from_value(value).map_err(|e| format!("Not a Kleaner tasks file ({e})"))?;
    if file.tasks.len() > 200 {
        return Err("Not a Kleaner tasks file (more than 200 tasks)".into());
    }
    let names: Vec<String> = config().tasks.iter().map(|s| s.task.name.clone()).collect();
    Ok(file
        .tasks
        .into_iter()
        .map(|mut t| {
            let refused = refused(&t.clean);
            let name = t.name.trim().to_string();
            let taken = names.iter().any(|n| same(n, &name));
            t.clean.retain(|id| check(id).is_ok());
            let (task, error) = match t.clean.is_empty() {
                true => (None, None),
                false => match validate(t) {
                    Ok(t) => (Some(t), None),
                    Err(e) => (None, Some(e)),
                },
            };
            ImportItem { name, task, refused, error, taken }
        })
        .collect())
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    /// Garder les deux si le nom est pris.
    Add,
    Replace,
    Skip,
}

fn free_name(c: &Config, name: &str) -> String {
    let taken = |n: &str| c.tasks.iter().any(|s| same(&s.task.name, n));
    if !taken(name) {
        return name.to_string();
    }
    // Nom raccourci si besoin : « (12) » ne doit pas dépasser la limite.
    let base: String = name.chars().take(70).collect();
    (2..).map(|n| format!("{base} ({n})")).find(|n| !taken(n)).unwrap_or_else(|| name.to_string())
}

fn merge(c: &mut Config, items: Vec<ImportItem>, choices: &[Choice]) -> usize {
    let mut done = 0;
    for (i, item) in items.into_iter().enumerate() {
        let choice = choices.get(i).copied().unwrap_or(Choice::Skip);
        let Some(mut task) = item.task.filter(|_| choice != Choice::Skip) else { continue };
        done += 1;
        match c.tasks.iter_mut().find(|s| choice == Choice::Replace && same(&s.task.name, &task.name)) {
            // Toujours désactivée : l'utilisateur la relit avant de l'allumer.
            Some(s) => (s.task, s.enabled, s.state) = (task, false, State::default()),
            None => {
                task.name = free_name(c, &task.name);
                add(c, task, false);
            }
        }
    }
    done
}

/// Importe un fichier partagé, un choix par tâche. Les tâches actuelles sont sauvegardées avant.
pub fn import(app: &AppHandle, text: &str, choices: &[Choice]) -> Result<usize, String> {
    let items = read_shared(text)?;
    let current = file();
    let mut entry = journal::Entry::new("tasks-import");
    if current.is_file() {
        let dir = journal::data_dir().join("backups");
        let backup = dir.join(format!("tasks-{}.json", now()));
        std::fs::create_dir_all(&dir).and_then(|_| std::fs::copy(&current, &backup)).map_err(|e| format!("Backup failed, nothing was imported: {e}"))?;
        entry.paths = vec![backup.display().to_string()];
    }
    let done = change(app, |c| Ok(merge(c, items, choices)))?;
    entry.files = done as u64;
    let _ = journal::append(&journal::data_dir(), &entry);
    Ok(done)
}

/// Fichier choisi par l'utilisateur : son nom et son texte. Trop gros : refusé sans être lu.
pub fn read_file(path: &std::path::Path) -> Result<(String, String), String> {
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 1_000_000 {
        return Err("Not a Kleaner tasks file (too big)".into());
    }
    let text = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok((path.file_name().unwrap_or_default().to_string_lossy().into_owned(), String::from_utf8_lossy(&text).into_owned()))
}

/// Fenêtre de Windows : « Enregistrer sous » avec le nom proposé, ou « Ouvrir » sans nom. `None` : annulé.
/// Pas le sélecteur de la page web : celui de WebView2 ne s'ouvre pas quand Kleaner est admin.
pub fn ask_where(owner: isize, name: Option<&str>) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let mut path = [0u16; 1024];
    for (slot, c) in path.iter_mut().zip(wide(name.unwrap_or_default())) {
        *slot = c;
    }
    let filter = wide(if name.is_some() { "Kleaner (*.kleaner.json)\0*.kleaner.json\0" } else { "Kleaner (*.json)\0*.json\0" });
    let ext = wide("kleaner.json");
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner as _,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrDefExt: ext.as_ptr(),
        Flags: OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY | if name.is_some() { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST },
        ..Default::default()
    };
    if unsafe { if name.is_some() { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) } } == 0 {
        return None;
    }
    let len = path.iter().position(|&c| c == 0).unwrap_or(0);
    Some(PathBuf::from(String::from_utf16_lossy(&path[..len])))
}

// --- Moteur ---

/// Pourquoi une tâche se lance maintenant.
enum Trigger {
    /// Heure venue, ou nouvel essai.
    Due,
    Closed(Vec<String>),
    /// « Lancer maintenant » : batterie, jeu et minimum à libérer ne comptent pas.
    Manual,
}

/// Ce que fait un passage, décidé avant de toucher à quoi que ce soit.
#[derive(Debug, Default)]
struct Plan {
    ready: Vec<Cleaner>,
    /// Applis encore ouvertes : (nettoyage, processus).
    blocked: Vec<(String, Vec<String>)>,
    admin: Vec<String>,
    refused: Vec<String>,
}

fn plan(ids: &[String], o: &Options, processes: &str, installed: bool, elevated: bool) -> Plan {
    let mut p = Plan::default();
    for id in ids {
        match check_for(id, installed) {
            Err(_) => p.refused.push(id.clone()),
            Ok(c) if c.admin && !elevated => p.admin.push(id.clone()),
            Ok(c) => {
                let open = catalog::running_in(processes, &c.close);
                if open.is_empty() { p.ready.push(effective(c, o)) } else { p.blocked.push((id.clone(), open)) }
            }
        }
    }
    p
}

/// Nettoyages concernés : à la fermeture d'une appli, les siens et ceux qui ne dépendent d'aucune appli.
fn concerned(clean: &[String], apps: &[String]) -> Vec<String> {
    let linked = |c: &Cleaner| c.close.is_empty() || c.close.iter().any(|x| apps.iter().any(|a| a.eq_ignore_ascii_case(x)));
    clean.iter().filter(|id| catalog::get(id).is_none_or(linked)).cloned().collect()
}

/// Un passage sauté : écrit au journal une fois, pas à chaque nouvel essai.
fn skip(app: &AppHandle, s: &Stored, detail: String, pending: Vec<String>, bytes: u64) -> Last {
    let last = Last { ts: now(), bytes, result: Outcome::Skipped, detail: Some(detail.clone()), files: 0 };
    let already = !s.state.pending.is_empty() && s.state.last.as_ref().is_some_and(|l| l.result == Outcome::Skipped && l.detail == last.detail);
    if !already {
        let mut e = journal::Entry::new("task-skip");
        e.task = Some(s.task.name.clone());
        e.output = Some(detail);
        let _ = journal::append(&journal::data_dir(), &e);
    }
    record(app, s.id, &last, pending);
    last
}

/// Enregistre un passage. Trois échecs de suite : la tâche se coupe et l'utilisateur est prévenu.
fn record(app: &AppHandle, id: u32, last: &Last, pending: Vec<String>) {
    let failed = last.result == Outcome::Error;
    let off = change(app, |c| {
        let s = find(c, id)?;
        Ok(settle(&mut s.state, &mut s.enabled, last, pending).then(|| s.task.name.clone()))
    });
    if let Ok(Some(name)) = off {
        let mut e = journal::Entry::new("task-off");
        e.task = Some(name.clone());
        e.error = last.detail.clone();
        let _ = journal::append(&journal::data_dir(), &e);
        tray::notify_task(app, &name, tray::TaskNews::Off);
        tray::quit_if_invisible(app);
    } else if failed {
        let _ = app.emit("tasks-changed", ());
    }
}

/// Rend `true` si la tâche vient d'être coupée.
fn settle(s: &mut State, enabled: &mut bool, last: &Last, pending: Vec<String>) -> bool {
    s.since = last.ts;
    s.retry_at = last.ts + RETRY;
    s.pending = pending;
    if last.result != Outcome::Skipped {
        s.total_bytes += last.bytes;
        s.failures = if last.result == Outcome::Error { s.failures + 1 } else { 0 };
    }
    s.last = Some(last.clone());
    let off = *enabled && s.failures >= MAX_FAILURES;
    if off {
        *enabled = false;
        s.pending.clear();
    }
    off
}

/// `on_step` : (fait, total, identifiant) avant chaque nettoyage, puis (chemin, compte) pendant la suppression.
type Step<'a> = dyn FnMut(usize, usize, &str, Option<(&Path, &CleanReport)>) + 'a;

fn execute(app: &AppHandle, id: u32, trigger: Trigger, stop: &dyn Fn() -> bool, on_step: &mut Step<'_>) -> Result<Last, String> {
    let s = config().tasks.iter().find(|s| s.id == id).cloned().ok_or("Task not found")?;
    let manual = matches!(trigger, Trigger::Manual);
    let ids = match &trigger {
        Trigger::Manual => s.task.clean.clone(),
        Trigger::Closed(apps) => concerned(&s.task.clean, apps),
        // Nouvel essai avant l'heure suivante : seulement ce qui restait à faire.
        Trigger::Due if scheduled(&s.task.when, s.state.since, now(), logon(), started()).is_none_or(|t| t > now()) => s.state.pending.clone(),
        Trigger::Due => s.task.clean.clone(),
    };
    if !manual {
        if s.task.options.skip_on_battery && on_battery() {
            return Ok(skip(app, &s, "battery".into(), ids, 0));
        }
        if s.task.options.skip_during_game && full_screen() {
            return Ok(skip(app, &s, "game".into(), ids, 0));
        }
    }
    let _one = match catalog::CLEANING.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(_) if manual => catalog::CLEANING.lock().unwrap_or_else(|e| e.into_inner()),
        // Un nettoyage tourne déjà : on repasse dans une minute, sans rien noter.
        Err(_) => {
            change(app, |c| {
                let s = find(c, id)?;
                (s.state.since, s.state.pending, s.state.retry_at) = (now(), ids, now() + 60);
                Ok(())
            })?;
            return Ok(Last::default());
        }
    };
    let p = plan(&ids, &s.task.options, &catalog::process_list(), updater::is_protected(), crate::elevation::is_elevated());
    let open: Vec<String> = p.blocked.iter().flat_map(|b| b.1.iter().cloned()).collect();
    let mut pending: Vec<String> = p.blocked.into_iter().map(|b| b.0).collect();
    if p.ready.is_empty() {
        if !open.is_empty() {
            return Ok(skip(app, &s, format!("close:{}", open.join(", ")), pending, 0));
        }
        if !p.admin.is_empty() {
            return Ok(skip(app, &s, "admin".into(), Vec::new(), 0));
        }
        let last = Last { ts: now(), result: Outcome::Error, detail: Some(format!("Not allowed in a task: {}", p.refused.join(", "))), ..Default::default() };
        finish(app, &s, &last, pending, manual);
        return Ok(last);
    }
    if !manual && s.task.options.min_free_mb > 0 {
        let bytes: u64 = p.ready.iter().map(|c| catalog::estimate(c).bytes).sum();
        if bytes < s.task.options.min_free_mb * 1_000_000 {
            return Ok(skip(app, &s, "min".into(), pending, bytes));
        }
    }
    let dir = journal::data_dir();
    let total = p.ready.len();
    let (mut last, mut errors) = (Last::default(), Vec::new());
    for (n, c) in p.ready.iter().enumerate() {
        if stop() || catalog::QUITTING.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        on_step(n, total, &c.id, None);
        match catalog::execute_for(c, &dir, Some(&s.task.name), &mut |path, r| on_step(n, total, &c.id, Some((path, r)))) {
            // Ouverte entre-temps.
            Ok(r) if !r.blocked_by.is_empty() => pending.push(c.id.clone()),
            Ok(r) => {
                last.files += r.files;
                last.bytes += r.bytes;
                errors.extend(r.error);
            }
            Err(e) => errors.push(e),
        }
    }
    last.ts = now();
    // Un nettoyage raté parmi d'autres ne coupe pas la tâche : elle échoue si rien n'est parti.
    last.result = if !errors.is_empty() && last.files == 0 { Outcome::Error } else { Outcome::Ok };
    last.detail = errors.into_iter().next().or_else(|| (!open.is_empty()).then(|| format!("close:{}", open.join(", "))));
    finish(app, &s, &last, pending, manual);
    Ok(last)
}

/// Journal, état et notification d'un passage qui a eu lieu.
fn finish(app: &AppHandle, s: &Stored, last: &Last, pending: Vec<String>, manual: bool) {
    // Les nettoyages qui ont supprimé quelque chose ont déjà leur ligne.
    if last.files == 0 {
        let mut e = journal::Entry::new("task-run");
        e.task = Some(s.task.name.clone());
        e.error = last.detail.clone().filter(|_| last.result == Outcome::Error);
        let _ = journal::append(&journal::data_dir(), &e);
    }
    record(app, s.id, last, pending);
    if !manual && let Some(news) = news(s.task.options.notify, last) {
        tray::notify_task(app, &s.task.name, news);
    }
}

fn news(notify: Notify, last: &Last) -> Option<tray::TaskNews> {
    use tray::TaskNews::{Failed, Freed, Nothing};
    match (notify, last.result) {
        (Notify::Never, _) => None,
        (_, Outcome::Error) => Some(Failed),
        (Notify::OnError, _) => None,
        (_, _) if last.bytes > 0 => Some(Freed(last.bytes)),
        (Notify::Always, _) => Some(Nothing),
        _ => None,
    }
}

/// « Lancer maintenant », avec la progression dans la fenêtre d'attente.
pub fn run_now(app: &AppHandle, id: u32, stop: &dyn Fn() -> bool, on_step: &mut Step<'_>) -> Result<Last, String> {
    execute(app, id, Trigger::Manual, stop, on_step)
}

/// Fil des tâches, toutes les 5 s : une tâche « à la fermeture » qui vient d'être créée guette tout de suite. Les processus ne sont lus que s'il y a une appli à guetter.
pub fn start(app: AppHandle) {
    started();
    std::thread::spawn(move || {
        let mut seen: HashMap<String, u8> = HashMap::new();
        loop {
            let (active, watched) = {
                let c = config();
                let on: Vec<Stored> = if c.paused { Vec::new() } else { c.tasks.iter().filter(|s| s.enabled).cloned().collect() };
                let mut apps: Vec<String> = on.iter().filter_map(|s| if let When::Close { apps } = &s.task.when { Some(apps.clone()) } else { None }).flatten().collect();
                apps.sort();
                apps.dedup();
                (on, apps)
            };
            seen.retain(|a, _| watched.contains(a));
            let gone = if watched.is_empty() {
                Vec::new()
            } else {
                // Liste illisible : on ne conclut pas que tout s'est fermé.
                Some(catalog::process_list()).filter(|l| !l.is_empty()).map_or_else(Vec::new, |l| closed(&mut seen, &l, &watched))
            };
            for s in &active {
                let apps: Vec<String> = match &s.task.when {
                    When::Close { apps } => apps.iter().filter(|a| gone.contains(a)).cloned().collect(),
                    _ => Vec::new(),
                };
                let trigger = if !apps.is_empty() {
                    Trigger::Closed(apps)
                } else if next_run(s, now()).is_some_and(|t| t <= now()) {
                    Trigger::Due
                } else {
                    continue;
                };
                // Coupée, supprimée ou tout en pause pendant le passage : les nettoyages suivants ne démarrent pas.
                let stop = || {
                    let c = config();
                    c.paused || !c.tasks.iter().any(|x| x.id == s.id && x.enabled)
                };
                if !stop() {
                    let _ = execute(&app, s.id, trigger, &stop, &mut |_, _, _, _| {});
                }
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(clean: &[&str], when: When) -> Task {
        Task { name: "Light".into(), clean: clean.iter().map(|s| s.to_string()).collect(), when, options: Options::default() }
    }

    const SUNDAY: fn() -> When = || When::Weekly { day: Day::Sunday, time: "20:00".into(), catch_up: true };

    #[test]
    fn only_safe_cleanups_and_the_bin_are_allowed() {
        for id in ["windows-old", "component-store", "hibernation", "restore-points", "compact-os"] {
            assert_eq!(check_for(id, true).unwrap_err(), Refusal::Heavy, "{id}");
        }
        assert_eq!(check_for("dev-maven", true).unwrap_err(), Refusal::Ask);
        assert_eq!(check_for("windows-update-cache", true).unwrap_err(), Refusal::Manual);
        assert_eq!(check_for(r"C:\Users\me", true).unwrap_err(), Refusal::Unknown);
        assert_eq!(check_for("windows-temp", false).unwrap_err(), Refusal::Admin, "exe portable : jamais admin tout seul");
        assert!(check_for("windows-temp", true).is_ok());
        assert!(check_for("user-temp", false).is_ok() && check_for(BIN, false).is_ok());
        // Aucune entrée du catalogue ne passe avec un niveau lourd, un avis demandé ou une commande.
        for c in catalog::all().iter().filter(|c| c.id != BIN && check_for(&c.id, true).is_ok()) {
            assert!(c.level == Level::Safe && !c.ask && c.mode == Mode::Delete, "{}", c.id);
        }
    }

    #[test]
    fn options_only_keep_more_files() {
        let o = |d, bin| Options { min_age_days: d, recycle_bin_min_age_days: bin, ..Default::default() };
        let temp = catalog::get("user-temp").unwrap();
        assert_eq!(effective(temp, &o(0, 0)).older_than_hours, temp.older_than_hours, "jamais sous la limite du catalogue");
        assert_eq!(effective(temp, &o(7, 0)).older_than_hours, 7 * 24);
        let community = catalog::all().iter().find(|c| c.group == "community").unwrap();
        assert!(effective(community, &o(0, 0)).older_than_hours >= 24);
        let bin = catalog::get(BIN).unwrap();
        assert_eq!(effective(bin, &o(7, 30)).older_than_hours, 30 * 24);
        assert_eq!(effective(bin, &o(7, 0)).older_than_hours, 0, "0 = tout vider, choisi par l'utilisateur");
    }

    #[test]
    fn a_shared_file_holds_ids_only() {
        let ok = r#"{"kleaner":1,"tasks":[{"name":"Weekly cleanup","clean":["user-temp","windows-old","super-clean"],
            "when":{"type":"weekly","day":"sunday","time":"20:00","catchUp":true},
            "options":{"minAgeDays":7,"recycleBinMinAgeDays":30,"skipOnBattery":true,"notify":"if-freed"}}]}"#;
        let items = read_shared(ok).unwrap();
        assert_eq!(items[0].task.as_ref().unwrap().clean, ["user-temp"]);
        assert_eq!(items[0].refused.iter().map(|r| (r.id.as_str(), r.why)).collect::<Vec<_>>(), [("windows-old", Refusal::Heavy), ("super-clean", Refusal::Unknown)]);
        // Relu tel qu'exporté.
        let again = read_shared(&shared(vec![items[0].task.clone().unwrap()]).unwrap()).unwrap();
        assert_eq!(again[0].task, items[0].task);
        // Un chemin ou une commande : le fichier entier est refusé.
        assert!(read_shared(&ok.replace(r#""clean""#, r#""paths":["C:\\Users"],"clean""#)).is_err());
        assert!(read_shared(&ok.replace(r#""minAgeDays":7"#, r#""command":"del""#)).is_err());
        assert!(read_shared(r#"{"tasks":[]}"#).is_err());
        assert!(read_shared(&ok.replace(r#""kleaner":1"#, r#""kleaner":2"#)).unwrap_err().contains("newer"));
        // Heure impossible : cette tâche seulement est écartée.
        let bad = read_shared(&ok.replace("20:00", "25:00")).unwrap();
        assert!(bad[0].task.is_none() && bad[0].error.is_some());
    }

    #[test]
    fn a_picked_file_is_read_whole_unless_it_is_too_big() {
        let dir = std::env::temp_dir().join(format!("kleaner-pick-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.kleaner.json");
        std::fs::write(&file, "{}").unwrap();
        assert_eq!(read_file(&file).unwrap(), ("a.kleaner.json".to_string(), "{}".to_string()));
        std::fs::write(&file, vec![b' '; 1_000_001]).unwrap();
        assert!(read_file(&file).unwrap_err().starts_with("Not a Kleaner tasks file"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(read_file(&file).is_err());
    }

    #[test]
    fn imported_tasks_arrive_off_and_never_overwrite_unasked() {
        let mut c = Config::default();
        add(&mut c, task(&["user-temp"], SUNDAY()), true);
        let item = || ImportItem { name: "light".into(), task: Some(Task { name: "light".into(), ..task(&["thumbnails"], SUNDAY()) }), refused: vec![], error: None, taken: true };
        assert_eq!(merge(&mut c, vec![item()], &[Choice::Add]), 1);
        assert_eq!(c.tasks.iter().map(|s| (s.task.name.as_str(), s.enabled)).collect::<Vec<_>>(), [("Light", true), ("light (2)", false)]);
        assert_eq!(merge(&mut c, vec![item()], &[Choice::Skip]), 0);
        assert_eq!(merge(&mut c, vec![item()], &[]), 0, "pas de choix : rien");
        assert_eq!(merge(&mut c, vec![item()], &[Choice::Replace]), 1);
        assert_eq!((c.tasks.len(), c.tasks[0].enabled, c.tasks[0].task.clean[0].as_str()), (2, false, "thumbnails"));
    }

    #[test]
    fn invalid_tasks_are_refused() {
        assert!(validate(task(&["user-temp", "user-temp"], SUNDAY())).unwrap().clean.len() == 1);
        assert!(validate(task(&[], SUNDAY())).is_err());
        assert!(validate(task(&["windows-old"], SUNDAY())).is_err());
        assert!(validate(Task { name: " ".into(), ..task(&["user-temp"], SUNDAY()) }).is_err());
        assert!(validate(task(&["user-temp"], When::Every { every: 0, unit: Unit::Hours })).is_err(), "1 heure au minimum");
        assert!(validate(task(&["user-temp"], When::Close { apps: vec!["evil.exe".into()] })).is_err());
        assert!(validate(task(&["user-temp"], When::Close { apps: vec!["chrome.exe".into()] })).is_ok());
        assert_eq!((minutes("20:05"), minutes("24:00"), minutes("+1:00"), minutes("8:00")), (Some(1205), None, None, None));
    }

    #[test]
    fn weekly_runs_on_the_right_day_and_catches_up_once() {
        // Midi local un mercredi (27 mai 2026) : loin d'un changement d'heure et de minuit.
        let wednesday = local::to_unix(20_600 * DAY as i64 + 12 * HOUR as i64);
        assert_eq!((20_600 + 3) % 7, 2, "mercredi");
        let next = weekly_next(wednesday, Day::Sunday, 20 * 60);
        assert_eq!(local::from_unix(next), 20_604 * DAY as i64 + 20 * HOUR as i64);
        assert_eq!(weekly_next(next, Day::Sunday, 20 * 60), local::to_unix(20_611 * DAY as i64 + 20 * HOUR as i64), "strictement après");
        // Le jour même, avant puis après l'heure.
        assert_eq!(weekly_next(wednesday, Day::Wednesday, 13 * 60), wednesday + HOUR);
        assert!(weekly_next(wednesday, Day::Wednesday, 11 * 60) > wednesday + 6 * DAY);

        let run = |catch_up, now| scheduled(&When::Weekly { day: Day::Sunday, time: "20:00".into(), catch_up }, wednesday, now, 0, 0).unwrap();
        let late = next + 20 * DAY;
        assert_eq!(run(true, late), next, "en retard : dû tout de suite");
        assert!(run(false, late) > late, "sans rattrapage : on attend le suivant");
        assert_eq!(run(false, next + 60), next, "une minute de retard n'est pas un passage manqué");
    }

    #[test]
    fn startup_runs_once_per_sign_in() {
        let w = When::Startup { delay_minutes: 5 };
        assert_eq!(scheduled(&w, 100, 1100, 1000, 1010), Some(1310), "après le lancement de Kleaner");
        assert_eq!(scheduled(&w, 1200, 1300, 1000, 1010), None, "déjà passé depuis l'ouverture de session");
        assert_eq!(scheduled(&When::Every { every: 6, unit: Unit::Hours }, 1000, 0, 0, 0), Some(1000 + 6 * HOUR));
    }

    #[test]
    fn an_app_counts_as_closed_after_two_looks() {
        let apps = vec!["chrome.exe".to_string()];
        let mut seen = HashMap::new();
        assert!(closed(&mut seen, "\"other.exe\"\n", &apps).is_empty(), "jamais vue ouverte");
        assert!(closed(&mut seen, "\"chrome.exe\"\n", &apps).is_empty());
        assert!(closed(&mut seen, "\"other.exe\"\n", &apps).is_empty(), "peut-être un redémarrage");
        assert_eq!(closed(&mut seen, "\"other.exe\"\n", &apps), apps);
        assert!(closed(&mut seen, "\"other.exe\"\n", &apps).is_empty(), "une seule fois");
    }

    #[test]
    fn open_apps_wait_and_admin_needs_admin() {
        let ids: Vec<String> = ["user-temp", "browser-chrome", "windows-temp", "windows-old"].iter().map(|s| s.to_string()).collect();
        let p = plan(&ids, &Options::default(), "\"chrome.exe\"\n", true, false);
        assert_eq!(p.ready.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["user-temp"]);
        assert_eq!(p.blocked, [("browser-chrome".to_string(), vec!["chrome.exe".to_string()])]);
        assert_eq!((p.admin, p.refused), (vec!["windows-temp".to_string()], vec!["windows-old".to_string()]));
        // Edge fermé : son cache et les nettoyages sans appli, pas ceux des autres navigateurs.
        let clean: Vec<String> = ["user-temp", "browser-chrome", "browser-edge"].iter().map(|s| s.to_string()).collect();
        assert_eq!(concerned(&clean, &["msedge.exe".to_string()]), ["user-temp", "browser-edge"]);
    }

    #[test]
    fn three_failures_in_a_row_turn_the_task_off() {
        let (mut s, mut on) = (State::default(), true);
        let run = |result| Last { ts: 10, bytes: 5, result, ..Default::default() };
        assert!(!settle(&mut s, &mut on, &run(Outcome::Error), vec![]));
        assert!(!settle(&mut s, &mut on, &run(Outcome::Error), vec![]));
        assert!(!settle(&mut s, &mut on, &run(Outcome::Ok), vec![]), "une réussite remet à zéro");
        assert!(!settle(&mut s, &mut on, &run(Outcome::Skipped), vec!["x".into()]));
        assert_eq!((s.failures, s.pending.len(), s.total_bytes), (0, 1, 15), "un passage sauté ne compte pas");
        for off in [false, false, true] {
            assert_eq!(settle(&mut s, &mut on, &run(Outcome::Error), vec![]), off);
        }
        assert!(!on);
    }

    #[test]
    fn editing_or_enabling_restarts_the_schedule_but_keeps_the_history() {
        let mut c = Config::default();
        let id = put(&mut c, None, task(&["user-temp"], SUNDAY()), false).unwrap();
        let done = Last { ts: 10, bytes: 5, ..Default::default() };
        c.tasks[0].state = State { since: 10, last: Some(done.clone()), total_bytes: 5, failures: 2, pending: vec!["x".into()], retry_at: 20 };
        turn(&mut c, id, true).unwrap();
        let s = &c.tasks[0].state;
        assert!(c.tasks[0].enabled && s.since > 1_700_000_000, "jamais de passage « en retard » à l'activation");
        assert_eq!((s.failures, s.pending.len(), s.total_bytes, s.last.as_ref()), (0, 0, 5, Some(&done)));
        turn(&mut c, id, false).unwrap();
        assert!(!c.tasks[0].enabled && next_in(&c, now()).is_none());
        let renamed = Task { name: "Other".into(), ..task(&["thumbnails"], SUNDAY()) };
        assert_eq!(put(&mut c, Some(id), renamed, true), Ok(id));
        assert_eq!((c.tasks.len(), c.tasks[0].task.name.as_str(), c.tasks[0].state.total_bytes), (1, "Other", 5));
        assert!(put(&mut c, Some(99), task(&["user-temp"], SUNDAY()), true).is_err() && turn(&mut c, 99, true).is_err());
        // Plus rien d'autorisé : impossible à activer, mais toujours possible à couper.
        c.tasks[0].task.clean = vec!["windows-old".into()];
        assert!(turn(&mut c, id, true).unwrap_err().starts_with("Refused"));
        assert!(turn(&mut c, id, false).is_ok());
    }

    #[test]
    fn the_view_shows_the_next_run_and_what_is_refused() {
        let mut c = Config::default();
        let hours = |every| When::Every { every, unit: Unit::Hours };
        add(&mut c, Task { name: "Late".into(), ..task(&["user-temp"], hours(10)) }, true);
        add(&mut c, Task { name: "Soon".into(), ..task(&["user-temp", "windows-old"], hours(2)) }, true);
        add(&mut c, Task { name: "Off".into(), ..task(&["user-temp"], hours(1)) }, false);
        for s in &mut c.tasks {
            s.state.since = 1000;
        }
        assert_eq!(next_in(&c, 1000), Some(("Soon".into(), 1000 + 2 * HOUR)));
        // Un nouvel essai en attente passe avant l'heure prévue.
        (c.tasks[0].state.pending, c.tasks[0].state.retry_at) = (vec!["user-temp".into()], 1000 + RETRY);
        assert_eq!(next_in(&c, 1000), Some(("Late".into(), 1000 + RETRY)));
        let json = serde_json::to_value(view_of(&c, 1000)).unwrap();
        assert_eq!(json["tasks"][1]["refused"], serde_json::json!([{ "id": "windows-old", "why": "heavy" }]));
        assert_eq!((json["paused"].as_bool(), json["tasks"][2]["nextRun"].is_null()), (Some(false), true));
        let days = scheduled(&When::Every { every: 2, unit: Unit::Days }, 1000, 0, 0, 0);
        assert_eq!((days, scheduled(&When::Close { apps: vec![] }, 0, 0, 0, 0)), (Some(1000 + 2 * DAY), None));
    }

    #[test]
    fn exported_tasks_carry_no_history_and_come_back_the_same() {
        let mut c = Config::default();
        let a = add(&mut c, task(&["user-temp"], When::Startup { delay_minutes: 3 }), true);
        add(&mut c, Task { name: "Secret".into(), ..task(&["thumbnails"], SUNDAY()) }, true);
        c.tasks[0].state.total_bytes = 123_456;
        let text = export_from(&c, &[a]).unwrap();
        assert!(!text.contains("123456") && !text.contains("enabled") && !text.contains("Secret"), "{text}");
        let back = read_shared(&format!("\u{feff}{text}")).unwrap();
        assert_eq!(back[0].task.as_ref(), Some(&c.tasks[0].task));
        assert!(export_from(&c, &[]).is_err() && export_from(&c, &[99]).is_err());
    }

    #[test]
    fn huge_or_strange_files_are_refused() {
        assert!(read_shared(&" ".repeat(1_000_001)).unwrap_err().contains("too big"));
        let one = serde_json::to_value(task(&["user-temp"], SUNDAY())).unwrap();
        let many = serde_json::json!({ "kleaner": 1, "tasks": vec![one; 201] }).to_string();
        assert!(read_shared(&many).unwrap_err().contains("200"));
        for bad in ["", "[]", "null", "{\"kleaner\":\"1\"}", "{\"kleaner\":1,\"tasks\":5}"] {
            assert!(read_shared(bad).is_err(), "{bad}");
        }
        // Seulement des nettoyages refusés : rien d'importable, et la raison est donnée.
        let heavy = shared(vec![task(&["windows-old"], SUNDAY())]).unwrap();
        let items = read_shared(&heavy).unwrap();
        assert!(items[0].task.is_none() && items[0].refused[0].why == Refusal::Heavy);
        assert_eq!(merge(&mut Config::default(), items, &[Choice::Add]), 0);
    }

    /// Un nom libre se trouve toujours, sans dépasser la limite de 80 caractères.
    #[test]
    fn names_stay_unique_and_short() {
        let mut c = Config::default();
        let long = "é".repeat(80);
        for _ in 0..12 {
            let name = free_name(&c, &long);
            assert!(name.chars().count() <= 80);
            add(&mut c, Task { name, ..task(&["user-temp"], SUNDAY()) }, false);
        }
        let names: std::collections::HashSet<_> = c.tasks.iter().map(|s| s.task.name.clone()).collect();
        assert_eq!(names.len(), 12);
        assert!(c.tasks.iter().all(|s| check_rules(&s.task).is_ok()));
    }

    #[test]
    fn a_dry_run_uses_the_options_of_the_task() {
        let mut t = task(&["user-temp", BIN], SUNDAY());
        t.options.min_age_days = 12;
        let c = cleaners_of(t).unwrap();
        assert_eq!(c.iter().map(|c| c.older_than_hours).collect::<Vec<_>>(), [12 * 24, 30 * 24]);
        assert!(cleaners_of(task(&["windows-old"], SUNDAY())).is_err());
    }

    #[test]
    fn a_task_that_cannot_be_saved_changes_nothing() {
        let dir = std::env::temp_dir().join(format!("kleaner-tasks-ro-{}", std::process::id()));
        // Un dossier à la place du fichier : l'écriture échoue.
        let f = dir.join("tasks.json");
        std::fs::create_dir_all(&f).unwrap();
        std::fs::write(f.join("x"), b"x").unwrap();
        assert!(store(&f, &Config::default()).unwrap_err().starts_with("Tasks not saved"));
        assert!(f.join("x").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_pc_state_is_readable() {
        assert!(logon() <= now() && started() <= now());
        let _ = (on_battery(), full_screen());
        let t = local_time(now());
        assert!(t.wYear >= 2026 && (1..=12).contains(&t.wMonth));
    }

    #[test]
    fn unreadable_file_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("kleaner-tasks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = dir.join("tasks.json");
        let mut c = Config::default();
        add(&mut c, task(&["user-temp"], SUNDAY()), true);
        store(&f, &c).unwrap();
        assert_eq!(load(&f), c);
        std::fs::write(&f, "{oops").unwrap();
        assert!(load(&f).tasks.is_empty());
        assert!(std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("tasks-unreadable")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_locked_file_is_never_taken_for_an_empty_one() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("kleaner-tasks-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = dir.join("tasks.json");
        assert_eq!(load(&f), Config::default(), "pas encore de fichier");
        let mut c = Config::default();
        add(&mut c, task(&["user-temp"], SUNDAY()), true);
        store(&f, &c).unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&f).unwrap();
        let read = std::thread::spawn({
            let f = f.clone();
            move || load(&f)
        });
        std::thread::sleep(Duration::from_millis(500));
        drop(lock);
        assert_eq!(read.join().unwrap(), c, "lu dès que le fichier est libre");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_edited_by_hand_cannot_loop_nor_sleep_for_years() {
        let mut c = Config::default();
        add(&mut c, task(&["user-temp"], When::Every { every: 0, unit: Unit::Hours }), true);
        add(&mut c, task(&["user-temp"], When::Every { every: u32::MAX, unit: Unit::Days }), true);
        add(&mut c, Task { name: "bad\u{7}name".into(), ..task(&["user-temp"], SUNDAY()) }, true);
        add(&mut c, Task { options: Options { min_free_mb: u64::MAX, ..Default::default() }, ..task(&["user-temp"], SUNDAY()) }, true);
        // Nettoyage devenu interdit : la tâche reste active, `plan` le refuse à chaque passage.
        add(&mut c, task(&["windows-old", "user-temp"], SUNDAY()), true);
        c.tasks[4].state = State { since: 5000, retry_at: 1 << 40, ..Default::default() };
        let c = sane(c, 1000);
        assert_eq!(c.tasks.iter().map(|s| s.enabled).collect::<Vec<_>>(), [false, false, false, false, true]);
        assert_eq!((c.tasks[4].state.since, c.tasks[4].state.retry_at), (1000, 1000 + RETRY));
    }

    #[test]
    fn notifications_follow_the_choice() {
        let last = |bytes, result| Last { bytes, result, ..Default::default() };
        assert!(news(Notify::IfFreed, &last(0, Outcome::Ok)).is_none());
        assert!(matches!(news(Notify::IfFreed, &last(9, Outcome::Ok)), Some(tray::TaskNews::Freed(9))));
        assert!(matches!(news(Notify::Always, &last(0, Outcome::Ok)), Some(tray::TaskNews::Nothing)));
        assert!(matches!(news(Notify::OnError, &last(0, Outcome::Error)), Some(tray::TaskNews::Failed)));
        assert!(news(Notify::Never, &last(0, Outcome::Error)).is_none());
    }

    /// Lecture seule sur la vraie machine : session, batterie, plein écran, Corbeille de plus de 30 jours.
    #[test]
    #[ignore]
    fn real() {
        println!("ouverture de session : {} (maintenant {}), batterie {}, plein écran {}", logon(), now(), on_battery(), full_screen());
        let (r, list) = catalog::preview(&effective(catalog::get(BIN).unwrap(), &Options::default()));
        println!("Corbeille > 30 jours : {r:?}, exemples {:?}", list.iter().take(3).collect::<Vec<_>>());
        println!("applis reconnues : {}", known_apps().len());
        assert!(logon() > 1_700_000_000 && logon() <= now());
    }
}
