//! Moteur du catalogue : tout ce que Kleaner peut supprimer définitivement est décrit dans
//! `cleaners.json`. Ce qui n'y figure pas ne peut pas être supprimé.

use crate::{guard, journal};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, Metadata};
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, SystemTime};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const CATALOG_JSON: &str = include_str!("../cleaners.json");

/// Phrase anglaise → traduction, une table par langue (`texts/<langue>.json`). Phrase absente : l'interface montre l'anglais.
fn translations() -> &'static [(&'static str, HashMap<String, String>)] {
    static T: OnceLock<Vec<(&'static str, HashMap<String, String>)>> = OnceLock::new();
    T.get_or_init(|| {
        [
            ("es", include_str!("../texts/es.json")),
            ("de", include_str!("../texts/de.json")),
            ("it", include_str!("../texts/it.json")),
            ("pt", include_str!("../texts/pt.json")),
            ("ru", include_str!("../texts/ru.json")),
            ("zh", include_str!("../texts/zh.json")),
        ]
        .into_iter()
        .map(|(lang, json)| (lang, serde_json::from_str(json).expect("texts/<langue>.json invalide")))
        .collect()
    })
}

/// Texte affiché : français et anglais écrits à la main, autres langues ajoutées depuis `texts/`.
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(from = "TextSource")]
pub struct Text {
    pub fr: String,
    pub en: String,
    /// es, de, it, pt, ru, zh.
    #[serde(flatten, skip_serializing_if = "BTreeMap::is_empty")]
    pub more: BTreeMap<&'static str, String>,
}

#[derive(Deserialize)]
struct TextSource {
    fr: String,
    en: String,
}

impl From<TextSource> for Text {
    fn from(t: TextSource) -> Self {
        Text::new(t.en, t.fr)
    }
}

impl Text {
    pub fn new(en: impl Into<String>, fr: impl Into<String>) -> Self {
        let en = en.into();
        let more = translations().iter().filter_map(|(lang, map)| map.get(&en).map(|s| (*lang, s.clone()))).collect();
        Self { fr: fr.into(), en, more }
    }

    /// La même transformation dans chaque langue.
    pub fn map(&self, f: impl Fn(&str) -> String) -> Self {
        Self { fr: f(&self.fr), en: f(&self.en), more: self.more.iter().map(|(l, s)| (*l, f(s))).collect() }
    }

    /// Remplace `{nom}` par sa valeur dans chaque langue.
    pub fn with(&self, vars: &[(&str, &str)]) -> Self {
        self.map(|s| vars.iter().fold(s.to_string(), |acc, (k, v)| acc.replace(&format!("{{{k}}}"), v)))
    }

    /// Assemble deux textes langue par langue ; une langue absente d'un côté y prend l'anglais.
    pub fn join(&self, other: &Text, f: impl Fn(&str, &str) -> String) -> Self {
        let get = |t: &Text, l: &str| t.more.get(l).unwrap_or(&t.en).clone();
        let langs: Vec<&'static str> = self.more.keys().chain(other.more.keys()).copied().collect();
        Self {
            fr: f(&self.fr, &other.fr),
            en: f(&self.en, &other.en),
            more: langs.into_iter().map(|l| (l, f(&get(self, l), &get(other, l)))).collect(),
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Suppression du contenu des dossiers `paths`.
    #[default]
    Delete,
    /// Outil Windows officiel, géré par `id` (ex. vider la Corbeille).
    Command,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Coché par défaut, sans effet visible pour l'utilisateur.
    #[default]
    Safe,
    /// Carte dédiée, confirmation en deux étapes.
    Heavy,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct Cleaner {
    pub id: String,
    pub group: String,
    pub label: Text,
    /// Ce que ça supprime.
    pub what: Text,
    /// Pourquoi c'est inutile.
    pub why: Text,
    /// Ce que ça change pour l'utilisateur.
    pub effect: Text,
    #[serde(default)]
    pub paths: Vec<String>,
    /// Si non vide, seuls les fichiers dont le nom correspond sont supprimés (jokers `*` `?`).
    #[serde(default)]
    pub only: Vec<String>,
    /// Fichiers à garder : `dossier\motif`, ce dossier et ses sous-dossiers (`ExcludeKey` de Winapp2).
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Ne supprime que les fichiers plus vieux que ça (ex. temporaires d'un installeur en cours).
    #[serde(default)]
    pub older_than_hours: u64,
    /// Ne descend pas dans les sous-dossiers : seulement les fichiers directement dans chaque dossier de `paths`.
    #[serde(default)]
    pub flat: bool,
    #[serde(default)]
    pub admin: bool,
    /// Retire aussi des choses qu'on ne retélécharge pas (ex. bibliothèques Maven installées à la main) :
    /// jamais coché par « Cocher les éléments sans risque », jamais compté dans l'espace « sans risque ».
    #[serde(default)]
    pub ask: bool,
    pub mode: Mode,
    pub level: Level,
    /// Processus qui doivent être fermés ; sinon l'entrée est ignorée.
    #[serde(default)]
    pub close: Vec<String>,
    /// Commande affichée à l'utilisateur avant exécution (`mode: command`).
    #[serde(default)]
    pub command: Option<String>,
}

/// Le catalogue écrit à la main (`cleaners.json`).
pub fn base() -> &'static [Cleaner] {
    static BASE: OnceLock<Vec<Cleaner>> = OnceLock::new();
    BASE.get_or_init(|| serde_json::from_str(CATALOG_JSON).expect("cleaners.json invalide"))
}

/// Tout ce que Kleaner peut supprimer : le catalogue intégré et le catalogue communautaire Winapp2.
pub fn all() -> &'static [Cleaner] {
    static CATALOG: OnceLock<Vec<Cleaner>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut all = base().to_vec();
        all.extend(crate::winapp2::cleaners());
        all
    })
}

pub fn get(id: &str) -> Option<&'static Cleaner> {
    all().iter().find(|c| c.id == id)
}

/// `*` et `?`, insensible à la casse.
pub(crate) fn wildcard(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.to_lowercase().chars().collect(), name.to_lowercase().chars().collect());
    let (mut pi, mut ni, mut star, mut mark) = (0, 0, None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// Remplace `%VAR%` par sa valeur. `None` si une variable n'existe pas.
pub(crate) fn expand_env(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut parts = s.split('%');
    out.push_str(parts.next()?);
    while let Some(var) = parts.next() {
        out.push_str(&std::env::var(var).ok()?);
        out.push_str(parts.next().unwrap_or(""));
    }
    Some(out)
}

fn is_link(m: &Metadata) -> bool {
    m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

/// Dossiers réels correspondant à un chemin du catalogue (variables + jokers), sans traverser de lien.
pub fn resolve(pattern: &str) -> Vec<PathBuf> {
    let Some(expanded) = expand_env(pattern) else { return Vec::new() };
    let mut found = vec![PathBuf::new()];
    for comp in Path::new(&expanded).components() {
        let part = comp.as_os_str().to_string_lossy();
        let is_glob = matches!(comp, Component::Normal(_)) && part.contains(['*', '?']);
        found = found
            .into_iter()
            .flat_map(|base| -> Vec<PathBuf> {
                if !is_glob {
                    return vec![base.join(comp)];
                }
                let Ok(rd) = fs::read_dir(&base) else { return Vec::new() };
                rd.flatten()
                    .filter(|e| e.metadata().is_ok_and(|m| m.is_dir() && !is_link(&m)))
                    .filter(|e| wildcard(&part, &e.file_name().to_string_lossy()))
                    .map(|e| e.path())
                    .collect()
            })
            .collect();
    }
    static VITAL: OnceLock<guard::Vital> = OnceLock::new();
    let vital = VITAL.get_or_init(guard::Vital::from_env);
    found
        .into_iter()
        .filter(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !is_link(&m)))
        // `TEMP=D:\` ou `TEMP=…\Documents` : rien à nettoyer plutôt que tout un disque.
        .filter(|p| vital.may_empty(p))
        .collect()
}

#[derive(Serialize, Debug, Default, Clone, PartialEq)]
pub struct CleanReport {
    pub id: String,
    pub files: u64,
    pub bytes: u64,
    /// Fichiers verrouillés, refusés par la garde ou illisibles.
    pub skipped: u64,
    /// Processus à fermer avant de pouvoir nettoyer.
    pub blocked_by: Vec<String>,
    /// Sortie des commandes Windows lancées (DISM, powercfg…).
    pub output: Option<String>,
    pub error: Option<String>,
}

pub(crate) type DeleteProgress<'a> = dyn FnMut(&Path, &CleanReport) + 'a;

struct Walk<'a> {
    entry: &'a Cleaner,
    roots: &'a [PathBuf],
    cutoff: Option<SystemTime>,
    /// `entry.exclude` avec les variables remplacées, sous-dossiers compris.
    exclude: Vec<String>,
    dry_run: bool,
    report: CleanReport,
    /// Simulation : chemins et tailles de ce qui serait supprimé.
    listed: Option<Vec<(String, u64)>>,
}

impl Walk<'_> {
    fn wanted(&self, p: &Path, m: &Metadata) -> bool {
        let name = p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        let name_ok = self.entry.only.is_empty() || self.entry.only.iter().any(|pat| wildcard(pat, &name));
        let age_ok = self.cutoff.is_none_or(|c| m.modified().is_ok_and(|t| t < c));
        name_ok && age_ok && !self.excluded(p)
    }

    fn excluded(&self, p: &Path) -> bool {
        !self.exclude.is_empty() && {
            let p = p.to_string_lossy();
            self.exclude.iter().any(|x| wildcard(x, &p))
        }
    }

    /// Garde vérifiée sur le fichier ouvert, puis suppression de ce même fichier (lecture seule comprise) :
    /// rien ne peut changer entre la vérification et la suppression (voir `guard::delete_inside`).
    fn remove_file(&self, p: &Path) -> bool {
        guard::delete_inside(p, self.roots, false)
    }

    /// Nettoie le contenu de `dir`. Renvoie `true` si le dossier est vide ensuite.
    // shortcut: garde vérifiée fichier par fichier (sûr mais lent sur 100 k+ fichiers) ; vérifier par dossier si c'est trop lent.
    fn dir(&mut self, dir: &Path, progress: &mut DeleteProgress<'_>) -> bool {
        let Ok(rd) = fs::read_dir(dir) else {
            self.report.skipped += 1;
            return false;
        };
        let mut empty = true;
        for e in rd.flatten() {
            let p = e.path();
            if !self.dry_run {
                // Kleaner se ferme : on s'arrête là, et ce qui est déjà parti est écrit au journal.
                if QUITTING.load(Relaxed) {
                    return false;
                }
                progress(&p, &self.report);
            }
            let Ok(m) = e.metadata() else {
                empty = false;
                continue;
            };
            if is_link(&m) {
                empty = false; // jamais toucher un lien ni ce vers quoi il pointe
            } else if m.is_dir() {
                if self.entry.flat {
                    empty = false;
                    continue;
                }
                let sub_empty = self.dir(&p, progress);
                // Avec une limite d'âge, un dossier récent (date lue avant le nettoyage) reste, même vide :
                // un installeur en cours peut venir de le créer.
                let old_enough = self.cutoff.is_none_or(|c| m.modified().is_ok_and(|t| t < c));
                let removable = sub_empty && old_enough && self.entry.only.is_empty() && !self.dry_run;
                if !(removable && guard::delete_inside(&p, self.roots, true)) {
                    empty = false;
                }
            } else if !self.wanted(&p, &m) {
                empty = false;
            } else if self.dry_run || self.remove_file(&p) {
                if let Some(l) = &mut self.listed {
                    l.push((p.display().to_string(), m.len()));
                }
                self.report.files += 1;
                self.report.bytes += m.len();
                empty &= !self.dry_run;
            } else {
                self.report.skipped += 1;
                empty = false;
            }
        }
        empty
    }
}

/// Processus lancés, en minuscules, un « "nom.exe" » par ligne. Un appel suffit pour tout le catalogue.
/// Lu directement par l'API Windows (pas `tasklist`) : les tâches automatiques le relisent toutes les 5 secondes.
pub fn process_list() -> String {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    let mut out = String::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut e) != 0;
        while more {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            out.push_str(&format!("\"{}\"\n", String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase()));
            more = Process32NextW(snapshot, &mut e) != 0;
        }
        CloseHandle(snapshot);
    }
    out
}

/// Processus de `names` présents dans `list` (voir `process_list`), noms insensibles à la casse.
pub fn running_in(list: &str, names: &[String]) -> Vec<String> {
    names.iter().filter(|n| list.contains(&format!("\"{}\"", n.to_lowercase()))).cloned().collect()
}

/// Processus de la liste actuellement lancés.
pub fn running(names: &[String]) -> Vec<String> {
    if names.is_empty() {
        return Vec::new();
    }
    running_in(&process_list(), names)
}

fn walk(entry: &Cleaner, dry_run: bool, progress: &mut DeleteProgress<'_>) -> CleanReport {
    if !dry_run {
        let blocked_by = running(&entry.close);
        if !blocked_by.is_empty() {
            return CleanReport { id: entry.id.clone(), blocked_by, ..Default::default() };
        }
    }
    if entry.mode == Mode::Command {
        return commands::run(entry, dry_run, progress);
    }
    walk_paths(entry, dry_run, progress)
}

/// Vide le contenu des dossiers `paths` de l'entrée (ou compte seulement si `dry_run`).
fn walk_paths(entry: &Cleaner, dry_run: bool, progress: &mut DeleteProgress<'_>) -> CleanReport {
    let roots: Vec<PathBuf> = entry.paths.iter().flat_map(|p| resolve(p)).collect();
    walk_roots(entry, &roots, dry_run, false, progress).0
}

/// `dossier\motif` → le motif dans ce dossier, et à toute profondeur dessous. `None` si une variable manque.
fn expand_excludes(list: &[String]) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for x in list {
        let x = expand_env(x)?;
        let (dir, name) = x.rsplit_once('\\')?;
        out.push(format!("{dir}\\*\\{name}"));
        out.push(x);
    }
    Some(out)
}

fn walk_roots(
    entry: &Cleaner,
    roots: &[PathBuf],
    dry_run: bool,
    list: bool,
    progress: &mut DeleteProgress<'_>,
) -> (CleanReport, Vec<(String, u64)>) {
    let report = CleanReport { id: entry.id.clone(), ..Default::default() };
    let cutoff = (entry.older_than_hours > 0)
        .then(|| SystemTime::now() - Duration::from_secs(entry.older_than_hours * 3600));
    // Une exclusion illisible : on ne touche à rien plutôt que de supprimer ce qu'elle protège.
    let Some(exclude) = expand_excludes(&entry.exclude) else { return (report, Vec::new()) };
    let mut w = Walk { entry, roots, cutoff, exclude, dry_run, report, listed: list.then(Vec::new) };
    for r in roots {
        if !dry_run {
            progress(r, &w.report);
        }
        w.dir(r, progress);
    }
    (w.report, w.listed.unwrap_or_default())
}

/// Simulation : la liste exacte des fichiers qu'un nettoyage supprimerait. Ne modifie rien.
/// Les commandes Windows (DISM, powercfg…) n'ont pas de liste : seulement leur estimation.
pub fn preview(entry: &Cleaner) -> (CleanReport, Vec<(String, u64)>) {
    if entry.id == "recycle-bin" && entry.older_than_hours > 0 {
        return commands::preview_old_bin(entry);
    }
    if entry.mode == Mode::Command && entry.paths.is_empty() {
        return (estimate(entry), Vec::new());
    }
    let roots: Vec<PathBuf> = entry.paths.iter().flat_map(|p| resolve(p)).collect();
    walk_roots(entry, &roots, true, true, &mut |_, _| {})
}

/// Supprime définitivement des dossiers régénérables de projets (node_modules, target…),
/// trouvés par l'analyse. Même garde que le catalogue : liens jamais suivis, fichiers verrouillés ignorés.
pub fn delete_project_dirs(
    dirs: &[PathBuf],
    journal_dir: &Path,
    progress: &mut DeleteProgress<'_>,
) -> Result<CleanReport, String> {
    let entry = Cleaner {
        id: "project-artifacts".into(),
        group: "dev".into(),
        ..Default::default()
    };
    let (mut report, _) = walk_roots(&entry, dirs, false, false, progress);
    // Le dossier lui-même, une fois vide (la garde exige d'être strictement sous une racine : son parent).
    for d in dirs {
        progress(d, &report);
        let parent: Vec<PathBuf> = d.parent().map(Path::to_path_buf).into_iter().collect();
        guard::delete_inside(d, &parent, true);
    }
    let mut j = journal::Entry::new("clean:project-artifacts");
    j.paths = dirs.iter().map(|d| d.display().to_string()).collect();
    j.files = report.files;
    j.bytes = report.bytes;
    j.skipped = report.skipped;
    journal::append(journal_dir, &j).map_err(|e| format!("Log: {e}"))?;
    report.id = "project-artifacts".into();
    Ok(report)
}

/// Taille et nombre de fichiers qui seraient supprimés. Ne modifie rien.
pub fn estimate(entry: &Cleaner) -> CleanReport {
    walk(entry, true, &mut |_, _| {})
}

/// Un seul nettoyage à la fois : un clic attend la fin de la tâche automatique en cours, une tâche passe son tour.
pub static CLEANING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Kleaner se ferme pendant un nettoyage : la suppression en cours s'arrête, puis écrit sa ligne au journal.
pub static QUITTING: AtomicBool = AtomicBool::new(false);

/// Supprime et journalise. Refuse une entrée admin si Kleaner n'est pas élevé.
pub fn execute(
    entry: &Cleaner,
    journal_dir: &Path,
    progress: &mut DeleteProgress<'_>,
) -> Result<CleanReport, String> {
    execute_for(entry, journal_dir, None, progress)
}

/// Comme `execute`, avec le nom de la tâche automatique dans le journal. Une tâche passe souvent :
/// ses nettoyages sans rien à supprimer n'écrivent pas de ligne (le passage lui-même en a une, voir `tasks`).
pub fn execute_for(
    entry: &Cleaner,
    journal_dir: &Path,
    task: Option<&str>,
    progress: &mut DeleteProgress<'_>,
) -> Result<CleanReport, String> {
    if entry.admin && !crate::elevation::is_elevated() {
        return Err("Admin rights required: run the full scan.".into());
    }
    let mut report = walk(entry, false, progress);
    if !report.blocked_by.is_empty() {
        report.error = Some(format!("Close first: {}", report.blocked_by.join(", ")));
    }
    if task.is_some() && report.files == 0 && (report.error.is_none() || !report.blocked_by.is_empty()) {
        return Ok(report);
    }
    let mut j = journal::Entry::new(format!("clean:{}", entry.id));
    j.paths = entry.paths.clone();
    j.files = report.files;
    j.bytes = report.bytes;
    j.skipped = report.skipped;
    j.error = report.error.clone();
    j.output = report.output.clone();
    j.task = task.map(str::to_string);
    journal::append(journal_dir, &j).map_err(|e| format!("Log: {e}"))?;
    Ok(report)
}

/// Entrées `mode: command`, une fonction par `id`. Uniquement des outils Windows officiels.
pub(crate) mod commands {
    use super::{CleanReport, Cleaner, DeleteProgress, resolve, walk_paths};
    use crate::guard;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::UI::Shell::{
        SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW, SHQUERYRBINFO, SHQueryRecycleBinW,
    };

    pub const IDS: [&str; 9] = [
        "recycle-bin",
        "memory-dump",
        "delivery-optimization",
        "windows-update-cache",
        "windows-old",
        "component-store",
        "hibernation",
        "restore-points",
        "compact-os",
    ];

    fn env_path(var: &str, rest: &str) -> Option<PathBuf> {
        std::env::var_os(var).map(|v| PathBuf::from(v).join(rest))
    }

    /// Lance un programme sans fenêtre et renvoie sa sortie (stdout + stderr).
    fn exec(program: &str, args: &[&str]) -> (bool, String) {
        match std::process::Command::new(crate::system::tool(program)).args(args).creation_flags(crate::system::CREATE_NO_WINDOW).output() {
            Ok(o) => {
                let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
                (o.status.success(), format!("> {program} {}\n{}", args.join(" "), text.trim()))
            }
            Err(e) => (false, format!("> {program} {}\n{e}", args.join(" "))),
        }
    }

    pub(crate) fn powershell(script: &str) -> (bool, String) {
        let script = format!("{} {script}", crate::system::PS_START);
        exec("powershell.exe", &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
    }

    /// Supprime un fichier, un dossier vide ou un lien (le lien lui-même, jamais sa cible).
    /// Ouverture en mode sauvegarde : avec le privilège de restauration (admin), Windows accorde la suppression
    /// sans regarder les droits du fichier ; les droits et le propriétaire ne sont jamais modifiés.
    fn delete_item(p: &std::path::Path) -> bool {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, DELETE, FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
            FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_INFO_EX, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileDispositionInfoEx, OPEN_EXISTING, SetFileInformationByHandle,
        };
        let wide: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
        let h = unsafe {
            CreateFileW(
                wide.as_ptr(),
                DELETE,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                std::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return false;
        }
        let info = FILE_DISPOSITION_INFO_EX {
            Flags: FILE_DISPOSITION_FLAG_DELETE | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
        };
        let ok = unsafe {
            SetFileInformationByHandle(h, FileDispositionInfoEx, (&info as *const FILE_DISPOSITION_INFO_EX).cast(), size_of::<FILE_DISPOSITION_INFO_EX>() as u32)
        } != 0;
        unsafe { CloseHandle(h) };
        ok
    }

    /// Supprime `dir` et tout ce qu'il contient sans jamais suivre un lien : une jonction est retirée, sa cible reste.
    /// Renvoie `true` si `dir` a disparu. Fichiers impossibles à supprimer : comptés dans `skipped`.
    pub(crate) fn delete_tree(
        dir: &std::path::Path,
        r: &mut CleanReport,
        progress: &mut DeleteProgress<'_>,
    ) -> bool {
        const REPARSE: u32 = 0x400;
        progress(dir, r);
        let Some(entries) = crate::scan::list_backup(dir) else {
            r.skipped += 1;
            return false;
        };
        let mut all = true;
        for e in entries {
            if super::QUITTING.load(super::Relaxed) {
                return false;
            }
            // `attrs` garde 0x400 seulement pour un vrai lien (voir `scan::Entry`).
            let ok = if e.is_dir && e.attrs & REPARSE == 0 {
                delete_tree(&e.path, r, progress)
            } else {
                progress(&e.path, r);
                let removed = delete_item(&e.path);
                if !removed {
                    r.skipped += 1;
                } else if !e.is_dir {
                    r.files += 1;
                    r.bytes += e.len;
                }
                removed
            };
            all &= ok;
        }
        if all {
            progress(dir, r);
        }
        all && delete_item(dir)
    }

    /// « C:\x » → « \\?\C:\x » : Windows.old dépasse souvent 260 caractères.
    fn verbatim(p: &std::path::Path) -> PathBuf {
        let s = p.display().to_string();
        if s.starts_with(r"\\?\") { p.to_path_buf() } else { PathBuf::from(format!(r"\\?\{s}")) }
    }

    fn file_size(p: Option<PathBuf>) -> u64 {
        p.and_then(|p| std::fs::metadata(p).ok()).map_or(0, |m| m.len())
    }

    /// Éléments de la Corbeille jetés il y a plus de `hours` heures, avec leur taille.
    fn old_bin(hours: u64) -> Result<Vec<(trash::TrashItem, u64)>, String> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let cutoff = now.saturating_sub(hours * 3600) as i64;
        let list = trash::os_limited::list().map_err(|e| e.to_string())?;
        Ok(list
            .into_iter()
            .filter(|i| old_enough(i, cutoff))
            .map(|i| {
                let size = size_of_item(Path::new(&i.id));
                (i, size)
            })
            .collect())
    }

    /// Date illisible (0 ou négative) : l'élément reste. Seuls les éléments rangés dans `$Recycle.Bin` sont acceptés.
    pub(super) fn old_enough(i: &trash::TrashItem, cutoff: i64) -> bool {
        i.time_deleted > 0 && i.time_deleted < cutoff && i.id.to_string_lossy().to_lowercase().contains(r":\$recycle.bin\")
    }

    /// Taille d'un fichier ou d'un dossier de la Corbeille, sans suivre les liens.
    fn size_of_item(p: &Path) -> u64 {
        let Ok(m) = std::fs::symlink_metadata(p) else { return 0 };
        if super::is_link(&m) {
            0
        } else if m.is_dir() {
            std::fs::read_dir(p).map_or(0, |rd| rd.flatten().map(|e| size_of_item(&e.path())).sum())
        } else {
            m.len()
        }
    }

    pub(super) fn preview_old_bin(entry: &Cleaner) -> (CleanReport, Vec<(String, u64)>) {
        let mut r = CleanReport { id: entry.id.clone(), ..Default::default() };
        let items = match old_bin(entry.older_than_hours) {
            Ok(i) => i,
            Err(e) => {
                r.error = Some(e);
                return (r, Vec::new());
            }
        };
        r.files = items.len() as u64;
        r.bytes = items.iter().map(|i| i.1).sum();
        (r, items.into_iter().map(|(i, size)| (i.original_path().display().to_string(), size)).collect())
    }

    /// Retire de la Corbeille seulement les éléments assez anciens. Compte ce qui a vraiment disparu.
    fn purge_old_bin(entry: &Cleaner) -> CleanReport {
        let r = CleanReport { id: entry.id.clone(), ..Default::default() };
        match old_bin(entry.older_than_hours) {
            Ok(items) if items.is_empty() => r,
            Ok(items) => CleanReport {
                output: Some(format!("Recycle Bin: items deleted more than {} days ago", entry.older_than_hours / 24)),
                ..purge(r, &items)
            },
            Err(e) => CleanReport { error: Some(e), ..r },
        }
    }

    pub(super) fn purge(mut r: CleanReport, items: &[(trash::TrashItem, u64)]) -> CleanReport {
        let done = trash::os_limited::purge_all(items.iter().map(|i| &i.0)).map_err(|e| e.to_string());
        for (i, size) in items {
            if std::fs::symlink_metadata(Path::new(&i.id)).is_err() {
                r.files += 1;
                r.bytes += size;
                crate::actions::drop_record(Path::new(&i.id));
            } else {
                r.skipped += 1;
            }
        }
        r.error = done.err();
        r
    }

    /// Taille actuelle (avant nettoyage) de ce que la commande retirerait.
    fn measure(entry: &Cleaner) -> CleanReport {
        let mut r = CleanReport { id: entry.id.clone(), ..Default::default() };
        match entry.id.as_str() {
            "recycle-bin" => {
                let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, i64Size: 0, i64NumItems: 0 };
                // Racine nulle = toutes les Corbeilles de tous les disques.
                if unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) } == 0 {
                    r.bytes = info.i64Size as u64;
                    r.files = info.i64NumItems as u64;
                }
            }
            "memory-dump" => {
                r.bytes = file_size(env_path("SystemRoot", "MEMORY.DMP"));
                r.files = u64::from(r.bytes > 0);
            }
            "hibernation" => {
                r.bytes = file_size(env_path("SystemDrive", "\\hiberfil.sys"));
                r.files = u64::from(r.bytes > 0);
            }
            "restore-points" => {
                let (_, out) = powershell(
                    "$s=@(Get-CimInstance Win32_ShadowCopy); $v=@($s | Group-Object VolumeName).Count; $u=(Get-CimInstance Win32_ShadowStorage | Measure-Object UsedSpace -Sum).Sum; \"$($s.Count) $v $([int64]$u)\"",
                );
                let nums: Vec<u64> = out.lines().last().unwrap_or("").split(' ').filter_map(|n| n.parse().ok()).collect();
                if let [count, drives, used] = nums[..] {
                    // On garde le plus récent de chaque disque : estimation proportionnelle.
                    r.files = count.saturating_sub(drives);
                    r.bytes = used.checked_div(count).map_or(0, |per| per * r.files);
                }
            }
            // Taille connue seulement après DISM ou compact.
            "component-store" | "compact-os" => {}
            _ => r = walk_paths(entry, true, &mut |_, _| {}),
        }
        r
    }

    pub fn run(entry: &Cleaner, dry_run: bool, progress: &mut DeleteProgress<'_>) -> CleanReport {
        // Corbeille par date (tâches automatiques) : jamais `SHEmptyRecycleBinW`, qui vide tout.
        if entry.id == "recycle-bin" && entry.older_than_hours > 0 {
            return if dry_run { preview_old_bin(entry).0 } else { purge_old_bin(entry) };
        }
        let before = measure(entry);
        if dry_run || !IDS.contains(&entry.id.as_str()) {
            return before;
        }
        let mut r = CleanReport { id: entry.id.clone(), ..Default::default() };
        // (succès, sortie) de chaque étape ; les étapes informatives sont marquées réussies.
        let mut steps: Vec<(bool, String)> = Vec::new();
        // compact ne supprime rien : le gain se lit dans l'espace libre du disque système.
        let mut freed = None;
        // (fichiers, octets) comptés pendant la suppression elle-même (Windows.old : la mesure avant/après ne lit pas tout).
        let mut counted: Option<(u64, u64)> = None;
        match entry.id.as_str() {
            "recycle-bin" if before.files > 0 => {
                let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
                let hr = unsafe {
                    SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), flags)
                };
                steps.push((hr == 0, format!("SHEmptyRecycleBinW -> {hr:#x}")));
            }
            "memory-dump" => {
                if let (Some(file), Some(root)) = (env_path("SystemRoot", "MEMORY.DMP"), std::env::var_os("SystemRoot")) {
                    let roots = [PathBuf::from(root)];
                    let res = guard::check_delete(&file, &roots)
                        .map_err(|e| e.to_string())
                        .and_then(|_| if guard::delete_inside(&file, &roots, false) { Ok(()) } else { Err("could not delete (in use?)".to_string()) });
                    steps.push((res.is_ok(), format!("delete {}: {res:?}", file.display())));
                }
            }
            "delivery-optimization" => steps.push(powershell("Delete-DeliveryOptimizationCache -Force")),
            "windows-update-cache" => {
                steps.push(powershell("Stop-Service wuauserv,bits -Force"));
                let w = walk_paths(entry, false, progress);
                r.skipped = w.skipped;
                // Relancé dans tous les cas, même si la suppression a échoué.
                steps.push(powershell("Start-Service wuauserv,bits"));
            }
            // Pas de takeown /R ni icacls /T : ils suivent les jonctions de Windows.old jusqu'au Windows en service.
            "windows-old" => {
                let privileges = ["SeBackupPrivilege", "SeRestorePrivilege"].map(crate::elevation::enable_privilege);
                steps.push((privileges.iter().all(|&p| p), format!("SeBackupPrivilege, SeRestorePrivilege: {privileges:?}")));
                let mut d = CleanReport::default();
                for root in entry.paths.iter().flat_map(|p| resolve(p)) {
                    let gone = delete_tree(&verbatim(&root), &mut d, progress);
                    steps.push((gone, format!("delete {} (links never followed): {}", root.display(), if gone { "done" } else { "not complete" })));
                }
                r.skipped = d.skipped;
                counted = Some((d.files, d.bytes));
            }
            "component-store" => {
                steps.push(exec("Dism.exe", &["/Online", "/Cleanup-Image", "/StartComponentCleanup"]));
            }
            "hibernation" => steps.push(exec("powercfg.exe", &["/hibernate", "off"])),
            "compact-os" => {
                let root = env_path("SystemDrive", "\\");
                let free = || root.as_deref().and_then(crate::scan::drive_space).map(|s| s.free);
                let start = free();
                steps.push(exec("compact.exe", &["/CompactOS:always"]));
                freed = start.zip(free()).map(|(a, b)| b.saturating_sub(a));
            }
            "restore-points" => steps.push(powershell(
                // Groupés par disque : chaque disque garde son point le plus récent.
                "$n=0; Get-CimInstance Win32_ShadowCopy | Group-Object VolumeName | ForEach-Object { $g=@($_.Group | Sort-Object InstallDate); if ($g.Count -gt 1) { $g | Select-Object -First ($g.Count-1) | Remove-CimInstance; $n += $g.Count-1 } }; \"$n point(s) removed, most recent one kept on each drive\"",
            )),
            _ => {}
        }
        if let Some((files, bytes)) = counted {
            (r.files, r.bytes) = (files, bytes);
        } else {
            let after = measure(entry);
            r.bytes = freed.unwrap_or(before.bytes.saturating_sub(after.bytes));
            r.files = before.files.saturating_sub(after.files);
        }
        r.output = Some(steps.iter().map(|s| s.1.as_str()).collect::<Vec<_>>().join("\n\n"));
        if steps.iter().any(|s| !s.0) {
            r.error = Some("A command failed, see the output.".into());
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::os::windows::fs::OpenOptionsExt;
    use std::process::Command;

    struct Sandbox(PathBuf);

    impl Sandbox {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("kleaner-catalog-{}-{name}", std::process::id()));
            let _ = Command::new("cmd").args(["/C", "rmdir", "/S", "/Q"]).arg(&dir).status();
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn file(&self, rel: &str, size: usize) -> PathBuf {
            let p = self.0.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, vec![0u8; size]).unwrap();
            p
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = Command::new("cmd").args(["/C", "rmdir", "/S", "/Q"]).arg(&self.0).status();
        }
    }

    fn text() -> Text {
        Text::new("x", "x")
    }

    #[test]
    fn text_helpers_apply_to_every_language() {
        // Sans passer par Text::new : ce test ne dépend pas des fichiers texts/.
        let raw = |en: &str, fr: &str, lang: &'static str, tr: &str| Text { en: en.into(), fr: fr.into(), more: [(lang, tr.to_string())].into() };
        let a = raw("Inside {dir}.", "Dans {dir}.", "de", "In {dir}.");
        let b = raw("Cache.", "Cache.", "es", "Caché.");
        let j = a.with(&[("dir", "X")]).join(&b, |x, y| format!("{x} {y}"));
        assert_eq!((j.en.as_str(), j.fr.as_str()), ("Inside X. Cache.", "Dans X. Cache."));
        assert_eq!(j.more["de"], "In X. Cache.", "allemand d'un côté, anglais de l'autre");
        assert_eq!(j.more["es"], "Inside X. Caché.");
        let json = serde_json::to_value(&j).unwrap();
        assert_eq!(json["de"], "In X. Cache.", "les autres langues sont à plat, à côté de fr et en");
        // Le catalogue lu depuis cleaners.json reçoit les traductions de texts/.
        let temp = &base().iter().find(|c| c.id == "user-temp").unwrap().label;
        assert_eq!((temp.more["de"].as_str(), temp.more["zh"].as_str()), ("Temporäre Dateien", "临时文件"));
    }

    #[test]
    fn translation_files_are_valid() {
        for (lang, map) in translations() {
            for (en, tr) in map {
                assert!(!tr.trim().is_empty(), "{lang} : traduction vide pour « {en} »");
                // Les gabarits gardent leurs {valeurs} et leurs {1} de capture.
                let marks = |s: &str| s.match_indices('{').map(|(i, _)| s[i..].split('}').next().unwrap_or("").to_string()).collect::<std::collections::BTreeSet<_>>();
                assert_eq!(marks(en), marks(tr), "{lang} : « {en} »");
            }
        }
    }

    fn cleaner(paths: Vec<String>) -> Cleaner {
        Cleaner { id: "test".into(), group: "test".into(), label: text(), what: text(), why: text(), effect: text(), paths, ..Default::default() }
    }

    fn journal_dir(s: &Sandbox) -> PathBuf {
        s.0.join("journal")
    }

    #[test]
    fn preview_lists_without_deleting() {
        let s = Sandbox::new("preview");
        let a = s.file("cache/a.bin", 100);
        s.file("cache/sub/b.bin", 50);
        let (r, list) = preview(&cleaner(vec![s.0.join("cache").display().to_string()]));
        assert_eq!((r.files, r.bytes, list.len()), (2, 150, 2));
        assert!(a.exists());
    }

    #[test]
    fn project_dirs_deleted_with_folder_and_logged() {
        let s = Sandbox::new("projdel");
        s.file("web/package.json", 10);
        let nested = s.file("web/node_modules/x/y.js", 100);
        let nm = s.0.join("web").join("node_modules");
        let mut updates = Vec::new();
        let r = delete_project_dirs(
            std::slice::from_ref(&nm),
            &journal_dir(&s),
            &mut |path, report| {
                updates.push((path.to_path_buf(), report.files, report.bytes));
            },
        )
        .unwrap();
        assert!(updates.contains(&(nested, 0, 0)));
        assert_eq!(updates.last(), Some(&(nm.clone(), 1, 100)));
        assert_eq!((r.files, r.bytes), (1, 100));
        assert!(!nm.exists(), "node_modules supprimé");
        assert!(s.0.join("web").join("package.json").exists(), "le projet reste");
    }

    #[test]
    fn wildcard_matches() {
        assert!(wildcard("thumbcache_*.db", "thumbcache_1024.db"));
        assert!(wildcard("*", "Profile 1"));
        assert!(wildcard("a?c", "ABC"));
        assert!(!wildcard("thumbcache_*.db", "iconcache_32.db"));
        assert!(!wildcard("*.db", "a.dbx"));
    }

    #[test]
    fn expand_env_vars() {
        let temp = std::env::var("TEMP").unwrap();
        assert_eq!(expand_env(r"%TEMP%\x").unwrap(), format!(r"{temp}\x"));
        assert_eq!(expand_env(r"C:\plain").unwrap(), r"C:\plain");
        assert!(expand_env(r"%KLEANER_NOPE_VAR%\x").is_none());
    }

    #[test]
    fn resolve_expands_profile_globs() {
        let s = Sandbox::new("glob");
        fs::create_dir_all(s.0.join("User Data/Default/Cache")).unwrap();
        fs::create_dir_all(s.0.join("User Data/Profile 1/Cache")).unwrap();
        fs::create_dir_all(s.0.join("User Data/Crashpad")).unwrap();
        let mut got = resolve(&format!(r"{}\User Data\*\Cache", s.0.display()));
        got.sort();
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(got[0].ends_with(r"Default\Cache"));
    }

    #[test]
    fn execute_empties_root_but_keeps_it() {
        let s = Sandbox::new("execute");
        let root = s.0.join("cache");
        s.file("cache/a.bin", 100);
        s.file("cache/sub/deep/b.bin", 50);
        let c = cleaner(vec![root.display().to_string()]);
        assert_eq!(estimate(&c).bytes, 150);
        let r = execute(&c, &journal_dir(&s), &mut |_, _| {}).unwrap();
        assert_eq!((r.files, r.bytes, r.skipped), (2, 150, 0));
        assert!(root.exists(), "la racine reste");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0, "contenu vidé");
        let log = journal::read_last(&journal_dir(&s), 1).unwrap();
        assert_eq!((log[0].action.as_str(), log[0].bytes), ("clean:test", 150));
    }

    #[test]
    fn excluded_files_are_kept_at_any_depth() {
        let s = Sandbox::new("exclude");
        let root = s.0.join("cache");
        let keep = [s.file("cache/keep.dat", 1), s.file("cache/a/b/KEEP.dat", 1), s.file("cache/vault/x/y.bin", 1)];
        let gone = [s.file("cache/a.bin", 1), s.file("cache/a/notkeep.dat", 1)];
        let mut c = cleaner(vec![root.display().to_string()]);
        c.exclude = vec![format!(r"{}\keep.dat", root.display()), format!(r"{}\vault\*", root.display())];
        assert_eq!(preview(&c).0.files, 2, "la simulation suit les exclusions");
        execute(&c, &journal_dir(&s), &mut |_, _| {}).unwrap();
        assert!(keep.iter().all(|p| p.exists()) && gone.iter().all(|p| !p.exists()));
        c.exclude = vec![r"%KLEANER_NOPE_VAR%\x".into()];
        assert_eq!(execute(&c, &journal_dir(&s), &mut |_, _| {}).unwrap().files, 0, "exclusion illisible : rien");
        assert!(keep.iter().all(|p| p.exists()));
    }

    #[test]
    fn junction_inside_root_never_followed() {
        let s = Sandbox::new("junction");
        let precious = s.file("docs/precious.txt", 10);
        s.file("cache/a.bin", 10);
        let ok = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(s.0.join("cache").join("trap"))
            .arg(s.0.join("docs"))
            .output()
            .unwrap();
        assert!(ok.status.success());
        let r = execute(
            &cleaner(vec![s.0.join("cache").display().to_string()]),
            &journal_dir(&s),
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(r.files, 1);
        assert!(precious.exists(), "la cible de la jonction est intacte");
    }

    #[test]
    fn locked_file_skipped_and_counted() {
        let s = Sandbox::new("locked");
        let f = s.file("cache/locked.bin", 10);
        s.file("cache/free.bin", 10);
        let _hold = File::options().read(true).share_mode(0).open(&f).unwrap();
        let r = execute(
            &cleaner(vec![s.0.join("cache").display().to_string()]),
            &journal_dir(&s),
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!((r.files, r.skipped), (1, 1));
        assert!(f.exists());
    }

    #[test]
    fn readonly_file_removed() {
        let s = Sandbox::new("readonly");
        let f = s.file("cache/ro.bin", 10);
        let mut p = fs::metadata(&f).unwrap().permissions();
        p.set_readonly(true);
        fs::set_permissions(&f, p).unwrap();
        let r = execute(
            &cleaner(vec![s.0.join("cache").display().to_string()]),
            &journal_dir(&s),
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(r.files, 1);
        assert!(!f.exists());
    }

    #[test]
    fn only_and_age_filters() {
        let s = Sandbox::new("filters");
        let keep = s.file("cache/keep.txt", 10);
        let fresh = s.file("cache/thumbcache_new.db", 10);
        let old = s.file("cache/thumbcache_old.db", 10);
        File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(48 * 3600))
            .unwrap();
        let mut c = cleaner(vec![s.0.join("cache").display().to_string()]);
        c.only = vec!["thumbcache_*.db".into()];
        c.older_than_hours = 24;
        fs::create_dir_all(s.0.join("cache").join("new-empty")).unwrap();
        let r = execute(&c, &journal_dir(&s), &mut |_, _| {}).unwrap();
        assert_eq!(r.files, 1);
        assert!(keep.exists() && fresh.exists() && !old.exists());
        c.only.clear();
        execute(&c, &journal_dir(&s), &mut |_, _| {}).unwrap();
        assert!(s.0.join("cache").join("new-empty").is_dir(), "dossier vide mais récent : gardé");
    }

    /// Winapp2 sans RECURSE : seulement le dossier lui-même (un `.log` de LevelDB dans un sous-dossier reste).
    #[test]
    fn flat_never_descends_into_subfolders() {
        let s = Sandbox::new("flat");
        let top = s.file("app/debug.log", 10);
        let deep = s.file("app/Local Storage/leveldb/000003.log", 10);
        let mut c = cleaner(vec![s.0.join("app").display().to_string()]);
        c.only = vec!["*.log".into()];
        c.flat = true;
        let r = execute(&c, &journal_dir(&s), &mut |_, _| {}).unwrap();
        assert_eq!(r.files, 1);
        assert!(!top.exists() && deep.exists());
        c.flat = false;
        execute(&c, &journal_dir(&s), &mut |_, _| {}).unwrap();
        assert!(!deep.exists(), "sans flat, la descente reste le comportement normal");
    }

    /// Windows.old : tout part, une jonction est retirée sans toucher sa cible, lecture seule ignorée, rien n'est suivi.
    #[test]
    fn delete_tree_removes_links_never_their_target() {
        let s = Sandbox::new("deltree");
        let live = s.file("live/precious.txt", 10);
        let old = s.0.join("old");
        s.file("old/a.bin", 100);
        let ro = s.file("old/sub/deep/ro.bin", 50);
        let mut p = fs::metadata(&ro).unwrap().permissions();
        p.set_readonly(true);
        fs::set_permissions(&ro, p).unwrap();
        let ok = Command::new("cmd").args(["/C", "mklink", "/J"]).arg(old.join("sub").join("link")).arg(s.0.join("live")).output().unwrap();
        assert!(ok.status.success());
        let mut r = CleanReport::default();
        let long = PathBuf::from(format!(r"\\?\{}", old.display()));
        assert!(
            commands::delete_tree(&long, &mut r, &mut |_, _| {}),
            "{r:?}"
        );
        assert_eq!((r.files, r.bytes, r.skipped), (2, 150, 0));
        assert!(!old.exists());
        assert!(live.exists(), "la cible de la jonction est intacte");
    }

    #[test]
    fn only_old_dated_items_of_the_real_bin_leave_it() {
        let item = |id: &str, time_deleted: i64| trash::TrashItem { id: id.into(), name: "a".into(), original_parent: r"C:\x".into(), time_deleted };
        let bin = r"C:\$Recycle.Bin\S-1-5-21\$RABC.txt";
        assert!(commands::old_enough(&item(bin, 100), 200));
        assert!(!commands::old_enough(&item(bin, 200), 200), "trop récent");
        assert!(!commands::old_enough(&item(bin, 0), 200), "date illisible : gardé");
        assert!(!commands::old_enough(&item(r"C:\Users\me\a.txt", 100), 200), "hors de la Corbeille : jamais");
    }

    /// Vraie Corbeille : jette un fichier de test, puis retire lui seul.
    #[test]
    #[ignore]
    fn purge_removes_only_the_given_item() {
        let s = Sandbox::new("bin-purge");
        let (a, b) = (s.file("purge-me.txt", 10), s.file("keep-me.txt", 10));
        trash::delete_all([&a, &b]).unwrap();
        let ours = || trash::os_limited::list().unwrap().into_iter().filter(|i| i.original_parent.ends_with(s.0.file_name().unwrap())).collect::<Vec<_>>();
        let all = ours();
        assert_eq!(all.len(), 2);
        let (gone, kept): (Vec<_>, Vec<_>) = all.into_iter().partition(|i| i.name.to_string_lossy().starts_with("purge-me"));
        assert!(commands::old_enough(&gone[0], i64::MAX), "identifiant inattendu : {:?}", gone[0].id);
        let record = crate::actions::record_of(Path::new(&gone[0].id)).unwrap();
        assert!(record.exists());
        let r = commands::purge(CleanReport::default(), &gone.into_iter().map(|i| (i, 10)).collect::<Vec<_>>());
        assert_eq!((r.files, r.bytes, r.skipped, r.error), (1, 10, 0, None));
        assert_eq!(ours().len(), 1, "l'autre reste");
        assert!(!record.exists(), "la fiche avec l'ancien chemin part aussi");
        commands::purge(CleanReport::default(), &kept.into_iter().map(|i| (i, 10)).collect::<Vec<_>>());
    }

    #[test]
    fn task_runs_are_logged_with_their_name_only_when_something_went() {
        let s = Sandbox::new("task-log");
        let root = s.file("cache/a.tmp", 3).parent().unwrap().to_path_buf();
        let c = Cleaner { id: "t".into(), ..cleaner(vec![root.display().to_string()]) };
        let j = journal_dir(&s);
        assert_eq!(execute_for(&c, &j, Some("Light"), &mut |_, _| {}).unwrap().files, 1);
        assert_eq!(execute_for(&c, &j, Some("Light"), &mut |_, _| {}).unwrap().files, 0);
        let log = journal::read_last(&j, 10).unwrap();
        assert_eq!(log.len(), 1, "rien à supprimer : pas de ligne");
        assert_eq!(log[0].task.as_deref(), Some("Light"));
    }

    #[test]
    fn running_process_blocks_entry() {
        let s = Sandbox::new("running");
        s.file("cache/a.bin", 10);
        let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().to_string();
        let mut c = cleaner(vec![s.0.join("cache").display().to_string()]);
        c.close = vec![me.clone()];
        let r = execute(&c, &journal_dir(&s), &mut |_, _| {}).unwrap();
        assert_eq!((r.files, r.blocked_by.clone()), (0, vec![me]));
        assert!(journal::read_last(&journal_dir(&s), 1).unwrap()[0].error.is_some());
    }

    // ---- Validation du vrai catalogue ----

    const ALLOWED_VARS: [&str; 8] = [
        "%TEMP%",
        "%LOCALAPPDATA%",
        "%APPDATA%",
        "%USERPROFILE%",
        "%SystemRoot%",
        "%ProgramData%",
        "%SystemDrive%",
        "%ProgramFiles(x86)%",
    ];
    const ADMIN_VARS: [&str; 3] = ["%SystemRoot%", "%ProgramData%", "%SystemDrive%"];
    /// Ce qui garde l'utilisateur connecté : jamais dans un chemin du catalogue.
    const FORBIDDEN: [&str; 11] = [
        "cookies",
        "local storage",
        "indexeddb",
        "login data",
        "session storage",
        "sessions",
        "service worker",
        "network",
        "web data",
        "history",
        "extensions",
    ];

    #[test]
    fn catalog_is_valid() {
        let cat = all();
        assert!(!cat.is_empty());
        let mut ids: Vec<&str> = cat.iter().map(|c| c.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), cat.len(), "ids en double");
        for c in cat {
            for (name, t) in [("label", &c.label), ("what", &c.what), ("why", &c.why), ("effect", &c.effect)] {
                for s in [&t.fr, &t.en] {
                    assert!(!s.trim().is_empty(), "{} : {name} vide", c.id);
                    assert!(!s.chars().any(char::is_control), "{} : {name} contient un caractère de contrôle", c.id);
                    assert!(s.chars().count() <= 140, "{} : {name} > 140 caractères", c.id);
                }
            }
            if c.mode == Mode::Delete {
                assert!(!c.paths.is_empty(), "{} : aucun chemin", c.id);
            }
        }
    }

    #[test]
    fn catalog_paths_are_narrow_and_admin_flagged() {
        for c in all() {
            for p in &c.paths {
                let var = ALLOWED_VARS.iter().find(|v| p.starts_with(**v));
                let var = var.unwrap_or_else(|| panic!("{} : {p} doit commencer par une variable autorisée", c.id));
                let rest = &p[var.len()..];
                assert!(rest.is_empty() || rest.starts_with('\\'), "{} : {p} : « \\ » manquant après la variable", c.id);
                assert!(!p.chars().any(char::is_control), "{} : {p:?} contient un caractère de contrôle", c.id);
                assert!(!rest.contains("\\\\"), "{} : {p} : « \\\\ » en double", c.id);
                // Seul %TEMP% peut être vidé en entier : ailleurs, au moins un sous-dossier.
                assert!(*var == "%TEMP%" || rest.trim_matches('\\').len() > 1, "{} : {p} trop large", c.id);
                assert!(!p.contains(".."), "{} : {p}", c.id);
                if ADMIN_VARS.contains(var) {
                    assert!(c.admin, "{} : {p} demande admin: true", c.id);
                }
            }
        }
    }

    #[test]
    fn command_entries_are_implemented_and_heavy_needs_admin() {
        for c in all() {
            if c.mode == Mode::Command {
                assert!(commands::IDS.contains(&c.id.as_str()), "{} : commande non implémentée", c.id);
                assert!(c.command.is_some(), "{} : commande à afficher manquante", c.id);
                let cmd = c.command.as_deref().unwrap_or("");
                // Un « % » suivi d'une lettre sans « \ » = variable collée au chemin (échappement perdu).
                assert!(!cmd.contains("%SystemRoot%M") && !cmd.contains("SoftwareDistributionDownload"), "{} : {cmd}", c.id);
                assert!(!cmd.chars().any(char::is_control), "{} : caractère de contrôle", c.id);
            }
            if c.level == Level::Heavy && c.id != "recycle-bin" {
                assert!(c.admin, "{} : heavy système sans admin", c.id);
            }
        }
    }

    #[test]
    fn catalog_never_targets_sessions_or_logins() {
        for c in all() {
            for p in &c.paths {
                for comp in p.to_lowercase().split('\\') {
                    assert!(!FORBIDDEN.contains(&comp), "{} : {p} touche « {comp} »", c.id);
                }
            }
        }
    }

    /// Estimation sur la vraie machine : `cargo test --release catalog::tests::estimate_real -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn estimate_real() {
        for c in all() {
            let r = estimate(c);
            println!("{:<28} {:>10.1} Mo  {:>7} fichiers", c.id, r.bytes as f64 / 1048576.0, r.files);
        }
    }

    /// Ancienne et nouvelle décision de suppression sur tous les fichiers que les nettoyages viseraient. Ne supprime rien.
    /// `cargo test --release catalog::tests::old_and_new_deletion_agree -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn old_and_new_deletion_agree() {
        let elevated = crate::elevation::is_elevated();
        let (mut files, mut same, mut locked) = (0u64, 0u64, 0u64);
        let (mut t_old, mut t_new) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
        let mut diff: Vec<String> = Vec::new();
        for c in all().iter().filter(|c| elevated || !c.admin) {
            let roots: Vec<PathBuf> = c.paths.iter().flat_map(|p| resolve(p)).collect();
            let (_, list) = walk_roots(c, &roots, true, true, &mut |_, _| {});
            for (p, _) in list {
                let p = PathBuf::from(p);
                files += 1;
                let t = std::time::Instant::now();
                let old = guard::check_delete(&p, &roots).is_ok();
                t_old += t.elapsed();
                let t = std::time::Instant::now();
                let new = guard::would_delete(&p, &roots, false);
                t_new += t.elapsed();
                if old == new {
                    same += 1;
                } else if old && {
                    // Ouvert par un programme sans partage de suppression : l'ancienne méthode échouait aussi au moment
                    // de supprimer (DeleteFileW demande le même accès DELETE).
                    use std::os::windows::fs::OpenOptionsExt;
                    const DELETE: u32 = 0x0001_0000;
                    fs::OpenOptions::new().access_mode(DELETE).share_mode(7).custom_flags(0x0020_0000).open(&p).is_err_and(|e| e.raw_os_error() == Some(32))
                } {
                    locked += 1;
                } else {
                    diff.push(format!("{} | ancien={old} nouveau={new} | {}", c.id, p.display()));
                }
            }
        }
        println!("{files} fichiers, {same} décisions identiques, {locked} verrouillés, {} écarts", diff.len());
        println!("temps : ancien {:?}, nouveau {:?}", t_old, t_new);
        for d in diff.iter().take(40) {
            println!("  {d}");
        }
        assert!(diff.is_empty(), "écarts entre l'ancienne et la nouvelle décision");
    }
}
