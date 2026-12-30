//! Actions qui modifient le disque. Chacune passe par `guard` et écrit dans le journal.

use crate::{guard, journal};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize, Debug, PartialEq, Default)]
pub struct ActionReport {
    pub files: u64,
    pub bytes: u64,
    /// Éléments qui n'ont pas pu partir (les autres sont partis), avec la raison donnée par Windows.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<String>,
}

/// Corbeille du disque de `p` : `Err` si Windows supprimerait définitivement (pas de Corbeille, ou réglée sur
/// « supprimer directement »), sinon (racine du disque, place maximale en octets si elle est connue).
fn bin_of(p: &Path) -> Result<(String, Option<u64>), &'static str> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW};
    const DRIVE_FIXED: u32 = 3;
    let wide: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    let mut mount = [0u16; 512];
    if unsafe { GetVolumePathNameW(wide.as_ptr(), mount.as_mut_ptr(), mount.len() as u32) } == 0 {
        return Ok((String::new(), None));
    }
    let root = String::from_utf16_lossy(&mount[..mount.iter().position(|&c| c == 0).unwrap_or(0)]).to_lowercase();
    if unsafe { GetDriveTypeW(mount.as_ptr()) } != DRIVE_FIXED {
        return Err("this drive has no Recycle Bin");
    }
    let mut volume = [0u16; 64];
    if unsafe { GetVolumeNameForVolumeMountPointW(mount.as_ptr(), volume.as_mut_ptr(), volume.len() as u32) } == 0 {
        return Ok((root, None));
    }
    // « \\?\Volume{guid}\ » → « {guid} », la clé de la Corbeille de ce disque.
    let volume = String::from_utf16_lossy(&volume[..volume.iter().position(|&c| c == 0).unwrap_or(0)]);
    let Some(guid) = volume.trim_end_matches('\\').rsplit("Volume").next().map(str::to_string) else { return Ok((root, None)) };
    let Ok(key) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{guid}"))
    else {
        return Ok((root, None));
    };
    if key.get_value::<u32, _>("NukeOnDelete").is_ok_and(|n| n != 0) {
        return Err("the Recycle Bin of this drive deletes permanently");
    }
    Ok((root, key.get_value::<u32, _>("MaxCapacity").ok().map(|mb| u64::from(mb) * 1024 * 1024)))
}

/// Pourquoi Windows supprimerait `p` définitivement au lieu de le mettre à la Corbeille, s'il le ferait.
/// Windows ouvre alors sa propre fenêtre de suppression définitive. Réglages inconnus : on laisse faire Windows.
fn bin_refusal(p: &Path, size: u64) -> Option<&'static str> {
    match bin_of(p) {
        Err(why) => Some(why),
        Ok((_, max)) => max.is_some_and(|m| size > m).then_some("too big for the Recycle Bin"),
    }
}

fn check_bin(p: &Path, size: u64) -> Result<(), String> {
    match bin_refusal(p, size) {
        Some(why) => Err(format!("Refused: {} would be deleted permanently ({why}). Delete it from Explorer if you are sure.", p.display())),
        None => Ok(()),
    }
}

/// Le lot entier tient-il dans la Corbeille de chaque disque ? Sinon Windows effacerait pour de bon
/// les éléments les plus anciens de la Corbeille, y compris ceux du début de ce lot.
fn check_bin_total(items: &[(PathBuf, u64)]) -> Result<(), String> {
    let mut per_drive: std::collections::HashMap<String, (u64, Option<u64>)> = std::collections::HashMap::new();
    for (p, size) in items {
        if let Ok((root, max)) = bin_of(p) {
            let e = per_drive.entry(root).or_insert((0, max));
            e.0 += size;
        }
    }
    match per_drive.into_iter().find(|(_, (sum, max))| max.is_some_and(|m| *sum > m)) {
        Some((root, (sum, max))) => Err(format!(
            "Refused: the selection on {} ({} GB) would be deleted permanently (too big for the Recycle Bin, {} GB). Send it in several times, emptying the Recycle Bin in between.",
            root.to_uppercase(),
            sum / 1_000_000_000,
            max.unwrap_or(0) / 1_000_000_000
        )),
        None => Ok(()),
    }
}

/// Envoie des fichiers choisis par l'utilisateur à la Corbeille.
/// Tout ou rien : si un seul chemin est refusé par la garde, rien n'est déplacé.
pub fn trash_files(paths: &[PathBuf], protected: &guard::Protected, journal_dir: &Path) -> Result<ActionReport, String> {
    let mut checked = Vec::with_capacity(paths.len());
    let mut sized = Vec::with_capacity(paths.len());
    let mut bytes = 0;
    for p in paths {
        let c = guard::check_trash(p, protected).map_err(|e| format!("Refused: {} ({e})", p.display()))?;
        let m = std::fs::metadata(&c).map_err(|e| format!("{} : {e}", p.display()))?;
        if !m.is_file() {
            return Err(format!("Refused: {} (only files can be sent to the Recycle Bin)", p.display()));
        }
        check_bin(&c, m.len())?;
        bytes += m.len();
        sized.push((c.clone(), m.len()));
        checked.push(c);
    }
    check_bin_total(&sized)?;

    let mut entry = journal::Entry::new("trash");
    entry.paths = checked.iter().map(|p| p.display().to_string()).collect();
    entry.files = checked.len() as u64;
    entry.bytes = bytes;
    let result = trash::delete_all(&checked).map_err(|e| e.to_string());
    if let Err(e) = &result {
        entry.error = Some(e.clone());
    }
    journal::append(journal_dir, &entry).map_err(|e| format!("Log: {e}"))?;
    result.map(|_| ActionReport { files: entry.files, bytes, ..Default::default() })
}

/// Envoie des dossiers entiers à la Corbeille (restes de programmes désinstallés).
/// Vérifications en tout ou rien (garde, Corbeille assez grande) ; puis un dossier à la fois : un dossier qui échoue
/// (fichier ouvert, chemin trop long…) n'empêche plus les autres de partir, et il est nommé avec la raison.
pub fn trash_dirs(paths: &[PathBuf], protected: &guard::Protected, journal_dir: &Path, sizes: &[u64]) -> Result<ActionReport, String> {
    let mut checked = Vec::with_capacity(paths.len());
    for (i, p) in paths.iter().enumerate() {
        let c = guard::check_trash(p, protected).map_err(|e| format!("Refused: {} ({e})", p.display()))?;
        if !std::fs::metadata(&c).is_ok_and(|m| m.is_dir()) {
            return Err(format!("Refused: {} (not a folder)", p.display()));
        }
        let size = sizes.get(i).copied().unwrap_or(0);
        check_bin(&c, size)?;
        checked.push((c, size, p));
    }
    check_bin_total(&checked.iter().map(|(c, size, _)| (c.clone(), *size)).collect::<Vec<_>>())?;
    let mut entry = journal::Entry::new("trash-leftovers");
    let mut report = ActionReport::default();
    for (dir, size, asked) in &checked {
        // Le crate ne dit pas toujours quel élément a échoué : on vérifie que le dossier a bien disparu.
        match trash::delete(dir).map_err(|e| e.to_string()) {
            Ok(()) if !dir.exists() => {
                entry.paths.push(dir.display().to_string());
                report.files += 1;
                report.bytes += size;
            }
            // Le chemin tel que l'interface l'a envoyé : elle s'en sert pour garder ce dossier dans sa liste.
            Ok(()) => report.failed.push(format!("{} (still there)", asked.display())),
            Err(e) => report.failed.push(format!("{} ({e})", asked.display())),
        }
    }
    entry.files = report.files;
    entry.bytes = report.bytes;
    entry.skipped = report.failed.len() as u64;
    entry.output = (!report.failed.is_empty()).then(|| report.failed.join("\n"));
    if report.files == 0 {
        entry.error = Some(format!("Nothing could be sent to the Recycle Bin: {}", report.failed.join("; ")));
    }
    journal::append(journal_dir, &entry).map_err(|e| format!("Log: {e}"))?;
    match entry.error {
        Some(e) => Err(e),
        None => Ok(report),
    }
}

/// Windows peut masquer l'extension dans le nom renvoyé (« photo » pour « photo.jpg ») :
/// on compare le dossier, puis le nom complet, ou le nom sans extension + l'extension de l'identifiant interne.
fn same_item(i: &trash::TrashItem, path: &Path) -> bool {
    let eq = |a: &std::ffi::OsStr, b: &str| a.to_string_lossy().eq_ignore_ascii_case(b);
    let Some(parent) = path.parent() else { return false };
    // Forme longue des deux côtés : « RUNNER~1 » et « runneradmin » désignent le même dossier.
    let full = |p: &Path| {
        std::fs::canonicalize(p)
            .map(|c| PathBuf::from(c.to_string_lossy().trim_start_matches(r"\\?\").to_string()))
            .unwrap_or_else(|_| p.to_path_buf())
    };
    if !full(&i.original_parent).as_os_str().eq_ignore_ascii_case(full(parent).as_os_str()) {
        return false;
    }
    let file = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let stem = path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase()));
    eq(&i.name, &file) || (eq(&i.name, &stem) && ext.is_some_and(|e| i.id.to_string_lossy().to_lowercase().ends_with(&e)))
}

/// Fiche `$I…` d'un élément `$R…` de la Corbeille : son nom, son ancien chemin et sa date.
pub(crate) fn record_of(id: &Path) -> Option<PathBuf> {
    let name = id.file_name()?.to_str()?;
    let rest = name.strip_prefix("$R")?;
    id.to_string_lossy().to_lowercase().contains(r":\$recycle.bin\").then(|| id.with_file_name(format!("$I{rest}")))
}

/// Retire la fiche d'un élément qui vient de quitter la Corbeille : la bibliothèque `trash` la laisse, avec l'ancien chemin.
pub(crate) fn drop_record(id: &Path) {
    let gone = std::fs::symlink_metadata(id).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
    if gone && let Some(record) = record_of(id) {
        let _ = std::fs::remove_file(record);
    }
}

/// Remet à leur place des éléments envoyés à la Corbeille par Kleaner (Journal → Restaurer).
/// Pour chaque chemin, l'élément le plus récemment supprimé à cet endroit est restauré.
pub fn restore_from_trash(paths: &[String], journal_dir: &Path) -> Result<ActionReport, String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    let mut chosen = Vec::new();
    let mut missing = 0;
    for p in paths {
        let path = Path::new(p);
        let found = items.iter().filter(|i| same_item(i, path)).max_by_key(|i| i.time_deleted);
        match found {
            // Le crate restaure avec le nom renvoyé par Windows, parfois sans extension : on remet le vrai nom.
            Some(i) => chosen.push(trash::TrashItem { name: path.file_name().unwrap_or(&i.name).to_os_string(), ..i.clone() }),
            None => missing += 1,
        }
    }
    let mut entry = journal::Entry::new("restore");
    entry.paths = chosen.iter().map(|i| i.original_path().display().to_string()).collect();
    entry.files = chosen.len() as u64;
    entry.skipped = missing;
    let ids: Vec<_> = chosen.iter().map(|i| PathBuf::from(&i.id)).collect();
    let result = if chosen.is_empty() { Ok(()) } else { trash::os_limited::restore_all(chosen).map_err(|e| e.to_string()) };
    ids.iter().for_each(|id| drop_record(id));
    if let Err(e) = &result {
        entry.error = Some(e.clone());
    }
    journal::append(journal_dir, &entry).map_err(|e| format!("Log: {e}"))?;
    result.map(|_| ActionReport { files: entry.files, bytes: 0, ..Default::default() })
}

/// Rapport de bug : version, Windows, droits, dernières actions et erreurs du journal.
/// Enregistré dans les rapports de Kleaner ; rien n'est envoyé.
pub fn bug_report(version: &str, data_dir: &Path) -> Result<PathBuf, String> {
    use crate::system::CREATE_NO_WINDOW;
    use std::os::windows::process::CommandExt;
    let windows = std::process::Command::new(crate::system::tool("cmd.exe"))
        .args(["/C", "ver"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let entries = journal::read_last(data_dir, 50).unwrap_or_default();
    let errors: Vec<&journal::Entry> = entries.iter().filter(|e| e.error.is_some()).collect();
    let mut text = format!(
        "# Kleaner bug report\n\n- Kleaner: {version}\n- Windows: {windows}\n- Admin: {}\n- Architecture: {}\n\n## Errors ({})\n\n",
        crate::elevation::is_elevated(),
        std::env::consts::ARCH,
        errors.len()
    );
    for e in &errors {
        text.push_str(&format!("- {} {}: {}\n", e.ts, e.action, e.error.as_deref().unwrap_or("")));
    }
    text.push_str("\n## Last actions (newest first)\n\n");
    for e in &entries {
        text.push_str(&format!("- {} {} files={} bytes={} skipped={}{}\n", e.ts, e.action, e.files, e.bytes, e.skipped, if e.error.is_some() { " ERROR" } else { "" }));
    }
    // Les chemins du journal ne sont pas inclus : ils peuvent contenir des noms personnels.
    text.push_str("\n(File paths are not included. Describe what you did and what happened in the GitHub issue.)\n");
    let dir = data_dir.join("rapports");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("kleaner-bug-{}.md", journal::Entry::new("x").ts));
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Enregistre un rapport Markdown dans `<data_dir>\rapports` et le journalise. Renvoie son chemin.
pub fn save_report(content: &str, data_dir: &Path) -> Result<PathBuf, String> {
    let mut entry = journal::Entry::new("report");
    let dir = data_dir.join("rapports");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("kleaner-rapport-{}.md", entry.ts));
    std::fs::write(&path, content).map_err(|e| e.to_string())?;
    entry.paths = vec![path.display().to_string()];
    entry.bytes = content.len() as u64;
    journal::append(data_dir, &entry).map_err(|e| format!("Log: {e}"))?;
    Ok(path)
}

/// Vérifie qu'un chemin est une photo ou une vidéo locale existante (pas un lien, pas un exe).
/// Seuls ces fichiers peuvent être affichés dans Kleaner ou ouverts avec le lecteur par défaut.
pub fn check_media(path: &Path) -> Result<PathBuf, String> {
    use crate::scan::{Category, category};
    use std::os::windows::fs::MetadataExt;
    if !matches!(category(path), Category::Videos | Category::Images) {
        return Err(format!("Not a photo or video: {}", path.display()));
    }
    // Chemin local uniquement (pas de partage réseau).
    if !path.is_absolute() || path.to_string_lossy().starts_with(r"\\") {
        return Err(format!("Not a local path: {}", path.display()));
    }
    let m = std::fs::symlink_metadata(path).map_err(|e| format!("{} : {e}", path.display()))?;
    if !m.is_file() || m.file_attributes() & 0x400 != 0 {
        return Err(format!("Not a regular file: {}", path.display()));
    }
    Ok(path.to_path_buf())
}

/// Ouvre une photo ou une vidéo avec l'application par défaut de Windows.
pub fn open_media(path: &Path) -> Result<(), String> {
    let file = check_media(path)?;
    if crate::system::shell_execute("open", file.as_os_str(), "") { Ok(()) } else { Err("No app can open this file.".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kleaner-actions-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn protected_path_refused_and_nothing_logged() {
        let d = temp("protected");
        let win = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("win.ini");
        let err = trash_files(&[win], &guard::Protected::from_env(), &d).unwrap_err();
        assert!(err.starts_with("Refused"), "{err}");
        assert!(journal::read_last(&d, 10).unwrap().is_empty());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn report_saved_under_data_dir_and_logged() {
        let d = temp("report");
        let p = save_report("# Rapport", &d).unwrap();
        assert!(p.starts_with(d.join("rapports")));
        assert_eq!(fs::read_to_string(&p).unwrap(), "# Rapport");
        assert_eq!(journal::read_last(&d, 1).unwrap()[0].action, "report");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn only_real_media_files_can_be_previewed() {
        let d = temp("media");
        let photo = d.join("photo.JPG");
        fs::write(&photo, b"x").unwrap();
        let exe = d.join("virus.exe");
        fs::write(&exe, b"x").unwrap();
        assert!(check_media(&photo).is_ok());
        assert!(check_media(&exe).unwrap_err().starts_with("Not a photo"));
        assert!(check_media(&d.join("absent.mp4")).is_err());
        assert!(check_media(Path::new(r"\\serveur\partage\film.mp4")).is_err());
        assert!(check_media(Path::new("relatif.mp4")).is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn only_records_of_the_real_bin_are_dropped() {
        let bin = r"C:\$Recycle.Bin\S-1-5-21\";
        assert_eq!(record_of(Path::new(&format!("{bin}$RABC.txt"))), Some(PathBuf::from(format!("{bin}$IABC.txt"))));
        assert_eq!(record_of(Path::new(&format!("{bin}desktop.ini"))), None);
        assert_eq!(record_of(Path::new(r"C:\Users\me\$RABC.txt")), None, "hors de la Corbeille : jamais");
    }

    #[test]
    fn trash_then_restore_brings_file_back() {
        let d = temp("restore");
        let f = d.join("restore-me.txt");
        fs::write(&f, b"hello").unwrap();
        trash_files(std::slice::from_ref(&f), &guard::Protected::from_env(), &d).unwrap();
        assert!(!f.exists());
        let item = trash::os_limited::list().unwrap().into_iter().filter(|i| same_item(i, &f)).max_by_key(|i| i.time_deleted).unwrap();
        let record = record_of(Path::new(&item.id)).unwrap();
        assert!(record.exists());
        let r = restore_from_trash(&[f.display().to_string()], &d).unwrap();
        assert_eq!(r.files, 1);
        assert!(!record.exists(), "la fiche avec l'ancien chemin part aussi");
        assert_eq!(fs::read(&f).unwrap(), b"hello");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn bug_report_has_version_and_no_paths() {
        let d = temp("bug");
        let mut e = journal::Entry::new("trash");
        e.paths = vec![r"C:\Users\secret\x".into()];
        e.error = Some("boom".into());
        journal::append(&d, &e).unwrap();
        let p = bug_report("9.9.9", &d).unwrap();
        let text = fs::read_to_string(p).unwrap();
        assert!(text.contains("9.9.9") && text.contains("boom"));
        assert!(!text.contains("secret"));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn appdata_roots_themselves_refused() {
        let d = temp("appdataroot");
        let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
        let err = trash_dirs(&[local], &guard::Protected::from_env(), &d, &[0]).unwrap_err();
        assert!(err.starts_with("Refused"), "{err}");
        fs::remove_dir_all(&d).unwrap();
    }

    /// Petit fichier sur C: : la Corbeille le prend. Plus gros que 1 Po : jamais.
    #[test]
    fn recycle_bin_limits() {
        let d = temp("bin");
        assert_eq!(bin_refusal(&d, 10), None);
        if bin_refusal(&d, 0).is_none() && bin_refusal(&d, u64::MAX / 2).is_some() {
            assert_eq!(bin_refusal(&d, u64::MAX / 2), Some("too big for the Recycle Bin"));
        }
        fs::remove_dir_all(&d).unwrap();
    }

    /// Restes : un dossier bloqué (fichier ouvert) n'empêche plus les autres de partir, et il est nommé.
    #[test]
    fn one_locked_folder_does_not_block_the_others() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = temp("dirs");
        let (free, busy) = (d.join("free"), d.join("busy"));
        fs::create_dir_all(&free).unwrap();
        fs::create_dir_all(&busy).unwrap();
        fs::write(free.join("a"), b"x").unwrap();
        fs::write(busy.join("b"), b"x").unwrap();
        let hold = fs::File::options().read(true).share_mode(0).open(busy.join("b")).unwrap();
        let r = trash_dirs(&[free.clone(), busy.clone()], &guard::Protected::from_env(), &d, &[10, 20]).unwrap();
        assert_eq!((r.files, r.bytes, r.failed.len()), (1, 10, 1), "{r:?}");
        assert!(r.failed[0].contains("busy") && !free.exists() && busy.exists());
        let log = journal::read_last(&d, 1).unwrap();
        assert_eq!((log[0].files, log[0].skipped, log[0].error.is_none()), (1, 1, true));
        drop(hold);
        restore_from_trash(&[free.display().to_string()], &d).unwrap();
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn batch_is_all_or_nothing() {
        let d = temp("batch");
        let ok = d.join("a.bin");
        fs::write(&ok, b"x").unwrap();
        let dir = d.join("folder");
        fs::create_dir(&dir).unwrap();
        let err = trash_files(&[ok.clone(), dir], &guard::Protected::from_env(), &d).unwrap_err();
        assert!(err.contains("only files"), "{err}");
        assert!(ok.exists(), "le fichier valide ne doit pas avoir bougé");
        fs::remove_dir_all(&d).unwrap();
    }
}
