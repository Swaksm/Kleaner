//! Mise à jour en un clic (version installée seulement) : télécharge `kleaner-setup.exe` de la version choisie,
//! vérifie son empreinte SHA-256 publiée à côté, puis lance l'installateur sans assistant ; l'appelant ferme Kleaner.
//! L'installateur Tauri : `/P` barre de progression seule (et ferme Kleaner s'il tourne encore), `/UPDATE` garde
//! l'installation et les raccourcis, `/R` relance Kleaner à la fin. Seule la demande admin de Windows reste.
//! Uniquement sur clic. L'adresse est construite ici à partir d'un numéro de version vérifié, jamais reçue de l'interface.

use crate::journal;
use crate::system::ps_run;
use std::path::{Path, PathBuf};

const RELEASES: &str = "https://github.com/Swaksm/Kleaner/releases/download";

/// Dossier de l'exe s'il a été mis là par l'installateur : son désinstalleur est à côté, et Windows connaît ce dossier
/// (clé écrite par l'installateur, en admin). Un `uninstall.exe` d'un autre programme dans Téléchargements ne suffit pas.
fn installed_dir() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let known: String = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Kleaner")
        .and_then(|k| k.get_value("InstallLocation"))
        .ok()?;
    (same_dir(&dir, &known) && dir.join("uninstall.exe").is_file()).then_some(dir)
}

/// Même dossier, guillemets, casse et « \ » final à part.
fn same_dir(dir: &Path, known: &str) -> bool {
    let known = known.trim().trim_matches('"').trim_end_matches('\\');
    !known.is_empty() && dir.as_os_str().eq_ignore_ascii_case(known)
}

/// Version installée par l'installateur, et non la version portable.
pub fn is_installed() -> bool {
    installed_dir().is_some()
}

/// Installée dans Program Files, où seul un admin peut remplacer l'exe : la seule version qui a le droit de démarrer
/// en admin sans invite et de lancer une tâche automatique qui demande les droits admin.
pub fn is_protected() -> bool {
    installed_dir().is_some_and(|d| in_program_files(&d))
}

fn in_program_files(dir: &Path) -> bool {
    // Lu dans HKLM : la variable `ProgramFiles` peut être changée par n'importe quel programme.
    let Ok(k) = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion") else { return false };
    let dir = dir.to_string_lossy().to_lowercase();
    ["ProgramFilesDir", "ProgramFilesDir (x86)"]
        .iter()
        .filter_map(|v| k.get_value::<String, _>(v).ok())
        .any(|p| dir.starts_with(&format!("{}\\", p.trim_end_matches('\\').to_lowercase())))
}

/// « 1.2.3 » ou « 1.2.3-rc4 » (avec ou sans « v ») : rien d'autre ne peut entrer dans l'adresse.
pub fn valid_version(v: &str) -> bool {
    let v = v.strip_prefix('v').unwrap_or(v);
    let (core, pre) = v.split_once('-').map_or((v, None), |(c, p)| (c, Some(p)));
    let parts: Vec<&str> = core.split('.').collect();
    let numeric = |s: &str| !s.is_empty() && s.len() <= 6 && s.bytes().all(|b| b.is_ascii_digit());
    parts.len() == 3 && parts.iter().all(|p| numeric(p)) && pre.is_none_or(|p| p.strip_prefix("rc").is_some_and(numeric))
}

/// Installateur vérifié. Tant que `lock` est ouvert, personne ne peut le modifier, le remplacer ni renommer son dossier :
/// ce qui est lancé est exactement ce qui a été vérifié.
#[derive(Debug)]
pub struct Setup {
    pub path: PathBuf,
    _lock: std::fs::File,
}

/// Bloque `file` (lecture seule pour tous) puis compare son empreinte.
fn lock_and_check(file: &Path, want: &str) -> Result<Setup, String> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    // Chemin réel d'abord : une jonction dans le chemin pourrait être redirigée après la vérification.
    let path = std::fs::canonicalize(file).map_err(|e| e.to_string())?;
    let path = PathBuf::from(path.to_string_lossy().trim_start_matches(r"\\?\"));
    let lock = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&path).map_err(|e| e.to_string())?;
    let (got, err, ok) = ps_run(&format!("(Get-FileHash -LiteralPath {} -Algorithm SHA256).Hash", crate::system::ps_quote(&path.display().to_string())))?;
    if !ok {
        return Err(err);
    }
    if got.len() != 64 || !got.eq_ignore_ascii_case(want) {
        drop(lock);
        let _ = std::fs::remove_file(&path);
        return Err("SHA-256 mismatch".into());
    }
    Ok(Setup { path, _lock: lock })
}

/// Télécharge l'installateur de `version` dans `dir` et vérifie son SHA-256.
pub fn download(version: &str, dir: &Path) -> Result<Setup, String> {
    if !valid_version(version) {
        return Err(format!("Refused: invalid version {version}"));
    }
    let version = version.trim_start_matches('v');
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("kleaner-setup-{version}.exe"));
    let base = format!("{RELEASES}/v{version}/kleaner-setup.exe");
    let path = crate::system::ps_quote(&file.display().to_string());
    // Empreinte publiée par release.yml : « <sha256>  kleaner-setup.exe ».
    let script = format!(
        "$ErrorActionPreference = 'Stop';
        Invoke-WebRequest -UseBasicParsing -Uri '{base}' -OutFile {path};
        $sum = (Invoke-WebRequest -UseBasicParsing -Uri '{base}.sha256').Content;
        if ($sum -is [byte[]]) {{ $sum = [Text.Encoding]::ASCII.GetString($sum) }}
        ($sum.Trim() -split '\\s+')[0]"
    );
    let (out, err, ok) = ps_run(&script)?;
    match out.lines().last() {
        Some(want) if ok => lock_and_check(&file, want.trim()),
        _ => Err(if err.is_empty() { "Download failed".into() } else { err }),
    }
}

/// Lance l'installateur téléchargé en mode automatique (il demande lui-même les droits admin) et l'écrit au journal.
pub fn launch(installer: &Setup, version: &str, journal_dir: &Path) -> Result<(), String> {
    let started = crate::system::shell_execute("open", installer.path.as_os_str(), "/P /UPDATE /R");
    let mut j = journal::Entry::new("update");
    j.paths = vec![version.to_string(), installer.path.display().to_string()];
    if !started {
        j.error = Some("Could not start the installer".into());
    }
    journal::append(journal_dir, &j).map_err(|e| format!("Log: {e}"))?;
    if started { Ok(()) } else { Err("Could not start the installer".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_versions_reach_the_url() {
        for ok in ["1.1.0", "v1.1.0", "1.2.0-rc3", "v10.20.30"] {
            assert!(valid_version(ok), "{ok}");
        }
        for bad in ["", "1.1", "1.1.0.0", "1.1.0-beta", "1.1.0-rc", "1.1.0/../../evil", "1.1.0?x=1", "1.1.0 & calc", "a.b.c"] {
            assert!(!valid_version(bad), "{bad}");
        }
    }

    #[test]
    fn a_neighbour_uninstaller_does_not_make_an_installed_version() {
        assert!(!is_installed() && !is_protected(), "exe de test : ni installé ni protégé");
        assert!(same_dir(Path::new(r"C:\Program Files\Kleaner"), "\"c:\\program files\\kleaner\\\""));
        assert!(!same_dir(Path::new(r"C:\Users\me\Downloads"), r"C:\Program Files\Kleaner"));
        assert!(!same_dir(Path::new(""), "\"\""), "clé vide");
        assert!(in_program_files(Path::new(r"C:\Program Files\Kleaner")) && !in_program_files(Path::new(r"C:\Program Files")));
        assert!(!in_program_files(Path::new(r"C:\Program Files Evil\Kleaner")) && !in_program_files(Path::new(r"D:\Apps\Kleaner")));
    }

    #[test]
    fn a_checked_installer_cannot_be_swapped() {
        let dir = std::env::temp_dir().join(format!("kleaner-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("setup.exe");
        std::fs::write(&f, b"abc").unwrap();
        const ABC: &str = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        let setup = lock_and_check(&f, &ABC.to_lowercase()).unwrap();
        assert!(std::fs::write(&f, b"evil").is_err() && std::fs::remove_file(&f).is_err(), "bloqué tant qu'il n'est pas lancé");
        assert!(std::fs::rename(&dir, dir.with_extension("moved")).is_err(), "son dossier aussi");
        assert_eq!(std::fs::read(&setup.path).unwrap(), b"abc");
        drop(setup);
        for want in ["", "0000", &ABC.replace('B', "C")] {
            std::fs::write(&f, b"abc").unwrap();
            assert_eq!(lock_and_check(&f, want).unwrap_err(), "SHA-256 mismatch", "{want}");
            assert!(!f.exists(), "fichier faux retiré");
        }
        assert!(download("1.0", &dir).unwrap_err().starts_with("Refused"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Sur la vraie machine (réseau) : `cargo test --release updater::tests::real_download -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_download() {
        let dir = std::env::temp_dir().join("kleaner-update-test");
        let f = super::download("1.0.0", &dir).unwrap();
        println!("{} ({} octets)", f.path.display(), std::fs::metadata(&f.path).unwrap().len());
        drop(f);
        assert!(super::download("0.0.1", &dir).is_err(), "version inexistante : erreur, rien de lancé");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
