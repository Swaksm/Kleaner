//! « Qu'est-ce que c'est ? » : explique un fichier ou dossier et dit si le supprimer casse quelque chose.
//! Ordre : fiches précises → catalogue de nettoyage → programme propriétaire → règles générales → inconnu.
//! Lecture seule. Kleaner ne devine jamais : sans correspondance, la réponse est « inconnu ».

use crate::catalog::{self, Text};
use crate::programs::Program;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::OnceLock;

const KNOWLEDGE_JSON: &str = include_str!("../knowledge.json");

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// Supprimable sans conséquence (ou recréé automatiquement).
    Safe,
    /// À nettoyer avec l'outil du logiciel ou le Nettoyage de Kleaner.
    Cleanup,
    /// Fait partie d'un programme : désinstaller pour libérer.
    Uninstall,
    /// Le supprimer casse un logiciel ou fait perdre des données.
    Breaks,
    /// Fichiers de l'utilisateur : à lui de décider.
    Personal,
    /// Système : ne jamais toucher.
    System,
    Unknown,
}

impl Verdict {
    /// Supprimer à la main est dangereux : confirmation renforcée.
    pub fn critical(self) -> bool {
        matches!(self, Verdict::Breaks | Verdict::System | Verdict::Uninstall)
    }
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    #[serde(rename = "match")]
    pub patterns: Vec<String>,
    #[serde(default)]
    pub generic: bool,
    /// Le dossier ne se supprime qu'en entier : un fichier dedans le casse.
    #[serde(default)]
    pub whole: bool,
    /// Fichier qui doit se trouver à côté du dossier reconnu (« target » n'est du Rust qu'à côté de Cargo.toml).
    #[serde(default)]
    pub beside: Option<String>,
    pub verdict: Verdict,
    #[serde(default)]
    pub cleaner: Option<String>,
    pub what: Text,
    pub consequence: Text,
    pub howto: Text,
    /// Page officielle (éditeur, Microsoft) qui confirme la règle. Affichée telle quelle, jamais ouverte toute seule.
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Rule,
    Cleaner,
    Program,
    Unknown,
}

#[derive(Serialize, Clone, Debug)]
pub struct Explanation {
    pub path: String,
    pub verdict: Verdict,
    pub source: Source,
    pub rule: Option<String>,
    pub cleaner: Option<String>,
    pub what: Text,
    pub consequence: Text,
    pub howto: Text,
    /// Mettre cet élément seul à la Corbeille casserait le dossier qui le contient.
    pub locked: bool,
    /// Source officielle de la règle appliquée, s'il y en a une.
    pub link: Option<String>,
}

pub fn rules() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| serde_json::from_str(KNOWLEDGE_JSON).expect("knowledge.json invalide"))
}

/// Le motif est en minuscules ; le chemin garde sa casse (pour les captures).
fn same(a: char, lower: char) -> bool {
    a == lower || a.to_lowercase().eq(std::iter::once(lower))
}

/// Jokers sur un chemin entier, insensibles à la casse :
/// `*` = n'importe quoi sauf `\` (capturé dans `caps`), `?` = un caractère sauf `\`,
/// `**` = n'importe quoi y compris `\`, et `**\` peut ne rien couvrir.
fn glob(p: &[char], s: &[char], caps: &mut Vec<String>) -> bool {
    match p {
        [] => s.is_empty(),
        ['*', '*', '\\', rest @ ..] => {
            glob(rest, s, caps) || (0..s.len()).any(|i| s[i] == '\\' && glob(rest, &s[i + 1..], caps))
        }
        ['*', '*', rest @ ..] => (0..=s.len()).any(|i| glob(rest, &s[i..], caps)),
        ['*', rest @ ..] => {
            let max = s.iter().position(|&c| c == '\\').unwrap_or(s.len());
            for i in (0..=max).rev() {
                caps.push(s[..i].iter().collect());
                if glob(rest, &s[i..], caps) {
                    return true;
                }
                caps.pop();
            }
            false
        }
        ['?', rest @ ..] => !s.is_empty() && s[0] != '\\' && glob(rest, &s[1..], caps),
        [c, rest @ ..] => !s.is_empty() && same(s[0], *c) && glob(rest, &s[1..], caps),
    }
}

fn lower_chars(s: &str) -> Vec<char> {
    s.to_lowercase().trim_end_matches('\\').chars().collect()
}

fn chars(s: &str) -> Vec<char> {
    s.trim_end_matches('\\').chars().collect()
}

/// Le motif désigne-t-il ce chemin ou un dossier qui le contient ?
/// Renvoie les captures des `*` et la longueur du dossier reconnu.
fn matches(pattern: &str, path: &[char]) -> Option<(Vec<String>, usize)> {
    let pat = lower_chars(&catalog::expand_env(pattern)?);
    let ends = path.iter().enumerate().filter(|(_, c)| **c == '\\').map(|(i, _)| i).chain([path.len()]);
    for end in ends {
        let mut caps = Vec::new();
        if glob(&pat, &path[..end], &mut caps) {
            return Some((caps, end));
        }
    }
    None
}

fn fill(t: &Text, caps: &[String]) -> Text {
    t.map(|s| caps.iter().enumerate().fold(s.to_string(), |acc, (i, c)| acc.replace(&format!("{{{}}}", i + 1), c)))
}

fn from_rule(path: &str, r: &Rule, caps: &[String], dir: &str) -> Explanation {
    let what = fill(&r.what, caps);
    let howto = fill(&r.howto, caps);
    if r.whole && dir.len() < path.trim_end_matches('\\').len() {
        return Explanation {
            path: path.to_string(),
            verdict: Verdict::Breaks,
            source: Source::Rule,
            rule: Some(r.id.clone()),
            cleaner: r.cleaner.clone(),
            what: Text::new("Inside {dir}.", "Dans {dir}.").with(&[("dir", dir)]).join(&what, |a, b| format!("{a} {b}")),
            consequence: Text::new("Deleting this file alone breaks the whole folder.", "Supprimer ce fichier seul casse tout le dossier."),
            howto: Text::new("Only the whole folder can go: {dir}.", "Seul le dossier entier peut partir : {dir}.")
                .with(&[("dir", dir)])
                .join(&howto, |a, b| format!("{a} {b}")),
            locked: true,
            link: r.source.clone(),
        };
    }
    Explanation {
        path: path.to_string(),
        verdict: r.verdict,
        source: Source::Rule,
        rule: Some(r.id.clone()),
        cleaner: r.cleaner.clone(),
        what,
        consequence: fill(&r.consequence, caps),
        howto,
        locked: false,
        link: r.source.clone(),
    }
}

fn under(path: &[char], dir: &[char]) -> bool {
    path.len() >= dir.len() && path[..dir.len()] == *dir && (path.len() == dir.len() || path[dir.len()] == '\\')
}

/// Contexte calculé une fois par lot : dossiers du catalogue et des programmes.
pub struct Context {
    cleaners: Vec<(Vec<char>, &'static catalog::Cleaner)>,
    programs: Vec<(Vec<char>, Program)>,
}

impl Context {
    pub fn new(programs: Vec<Program>) -> Self {
        let cleaners = catalog::all()
            .iter()
            .filter(|c| c.mode == catalog::Mode::Delete)
            .flat_map(|c| c.paths.iter().flat_map(|p| catalog::resolve(p)).map(move |p| (lower_chars(&p.display().to_string()), c)))
            .collect();
        let mut programs: Vec<_> =
            programs.into_iter().filter(|p| !p.location.is_empty()).map(|p| (lower_chars(&p.location), p)).collect();
        // Le dossier le plus précis gagne.
        programs.sort_by_key(|(dir, _)| std::cmp::Reverse(dir.len()));
        Self { cleaners, programs }
    }

    pub fn explain(&self, path: &str) -> Explanation {
        let lower = lower_chars(path);
        let original = chars(path);
        let first = |generic: bool| {
            rules().iter().filter(|r| r.generic == generic).find_map(|r| {
                let beside_ok = |dir: &str| r.beside.as_ref().is_none_or(|f| Path::new(dir).parent().is_some_and(|p| p.join(f).is_file()));
                r.patterns.iter().find_map(|p| matches(p, &original)).and_then(|(caps, end)| {
                    let dir = original[..end].iter().collect::<String>();
                    beside_ok(&dir).then(|| from_rule(path, r, &caps, &dir))
                })
            })
        };
        if let Some(e) = first(false) {
            return e;
        }
        if let Some((_, c)) = self.cleaners.iter().find(|(dir, _)| under(&lower, dir)) {
            return Explanation {
                path: path.to_string(),
                verdict: Verdict::Cleanup,
                source: Source::Cleaner,
                locked: false,
                link: None,
                rule: None,
                cleaner: Some(c.id.clone()),
                what: c.what.clone(),
                consequence: c.effect.clone(),
                howto: Text::new("Kleaner cleans it safely: Cleanup tab → {label}.", "Kleaner le nettoie sans risque : onglet Nettoyage → {label}.")
                    .join(&c.label, |a, label| a.replace("{label}", label)),
            };
        }
        if let Some((_, p)) = self.programs.iter().find(|(dir, _)| under(&lower, dir)) {
            let who = if p.publisher.is_empty() { p.name.clone() } else { format!("{} ({})", p.name, p.publisher) };
            return Explanation {
                path: path.to_string(),
                verdict: Verdict::Uninstall,
                source: Source::Program,
                locked: false,
                link: None,
                rule: None,
                cleaner: None,
                what: Text::new("Part of the program {who}.", "Fait partie du programme {who}.").with(&[("who", &who)]),
                consequence: Text::new(
                    "Deleting files by hand breaks {name} and leaves it half-installed.",
                    "Supprimer à la main casse {name} et le laisse à moitié installé.",
                )
                .with(&[("name", &p.name)]),
                howto: Text::new(
                    "Uninstall {name} from the Programs tab, or remove content from inside the app (e.g. games in its launcher).",
                    "Désinstalle {name} depuis l’onglet Programmes, ou retire le contenu depuis l’appli (ex. les jeux dans leur launcher).",
                )
                .with(&[("name", &p.name)]),
            };
        }
        if let Some(e) = first(true) {
            return e;
        }
        Explanation {
            path: path.to_string(),
            verdict: Verdict::Unknown,
            source: Source::Unknown,
            locked: false,
            link: None,
            rule: None,
            cleaner: None,
            what: Text::new("Kleaner doesn’t know this item.", "Kleaner ne connaît pas cet élément."),
            consequence: Text::new("Unknown: don’t delete it unless you know what it is.", "Inconnu : ne le supprime pas sans savoir ce que c’est."),
            howto: Text::new(
                "Open it in Explorer to see what’s inside, search the folder name online, or use « Report for an AI ».",
                "Ouvre-le dans l’Explorateur pour voir le contenu, cherche le nom du dossier en ligne, ou utilise « Rapport pour une IA ».",
            ),
        }
    }
}

/// Explique un lot de chemins (ex. les plus gros fichiers et dossiers de l'analyse).
pub fn explain_all(paths: &[String]) -> Vec<Explanation> {
    let ctx = Context::new(crate::programs::list());
    paths.iter().map(|p| ctx.explain(p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Context {
        Context { cleaners: Vec::new(), programs: Vec::new() }
    }

    fn local(rest: &str) -> String {
        format!("{}\\{rest}", std::env::var("LOCALAPPDATA").unwrap())
    }

    fn profile(rest: &str) -> String {
        format!("{}\\{rest}", std::env::var("USERPROFILE").unwrap())
    }

    fn g(p: &str, s: &str) -> bool {
        glob(&lower_chars(p), &chars(s), &mut Vec::new())
    }

    #[test]
    fn target_is_rust_only_next_to_cargo_toml() {
        let root = std::env::temp_dir().join(format!("kleaner-target-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["rust/target/debug", "other/target"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("rust/Cargo.toml"), b"").unwrap();
        let ctx = Context::new(Vec::new());
        let rule = |p: &str| ctx.explain(&root.join(p.replace('/', "\\")).display().to_string()).rule;
        assert_eq!(rule("rust/target").as_deref(), Some("rust-target-root"));
        assert_eq!(rule("rust/target/debug").as_deref(), Some("rust-target"), "règle précise d'abord");
        assert_ne!(rule("other/target").as_deref(), Some("rust-target-root"), "sans Cargo.toml : pas du Rust");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn glob_semantics() {
        assert!(g(r"c:\a\*\c", r"c:\a\b\c"));
        assert!(!g(r"c:\a\*\c", r"c:\a\b\x\c"));
        assert!(g(r"c:\a\**\c", r"c:\a\b\x\c"));
        assert!(g(r"c:\a\**\c", r"c:\a\c"), "**\\ peut ne rien couvrir");
        assert!(g(r"**\node_modules", r"d:\proj\web\node_modules"));
        assert!(g(r"**\*.iso", r"c:\Users\me\Downloads\ubuntu.ISO"));
        assert!(g(r"?:\$recycle.bin", r"D:\$Recycle.Bin"));
        assert!(!g(r"?:\$recycle.bin", r"D:\x\$Recycle.Bin"));
    }

    #[test]
    fn docker_vhdx_breaks_with_howto() {
        let e = ctx().explain(&local(r"Docker\wsl\disk\docker_data.vhdx"));
        assert_eq!((e.verdict, e.rule.as_deref()), (Verdict::Breaks, Some("docker-vhdx")));
        assert!(e.howto.en.contains("docker system prune"));
    }

    #[test]
    fn inside_a_known_folder_inherits() {
        let e = ctx().explain(&profile(r"Projects\web\node_modules\react\index.js"));
        assert_eq!(e.rule.as_deref(), Some("node-modules"));
        // Un fichier seul casse node_modules : on bloque et on renvoie au dossier entier.
        assert!(e.locked && e.verdict == Verdict::Breaks);
        assert!(e.howto.en.contains(r"web\node_modules"), "{}", e.howto.en);
        let dir = ctx().explain(&profile(r"Projects\web\node_modules"));
        assert!(!dir.locked && dir.verdict == Verdict::Safe);
    }

    #[test]
    fn captures_fill_names_with_original_case() {
        let e = ctx().explain(r"D:\SteamLibrary\steamapps\common\Hollow Knight\data.bin");
        assert_eq!(e.rule.as_deref(), Some("steam-game"));
        assert!(e.what.en.contains("Hollow Knight"), "{}", e.what.en);
    }

    #[test]
    fn specific_beats_generic_and_order_matters() {
        let saves = ctx().explain(&format!(r"{}\.minecraft\saves\World1", std::env::var("APPDATA").unwrap()));
        assert_eq!(saves.rule.as_deref(), Some("minecraft-saves"));
        let vdi = ctx().explain(&profile(r"VirtualBox VMs\ubuntu\ubuntu.vdi"));
        assert_eq!(vdi.rule.as_deref(), Some("virtualbox"));
        let other_vm = ctx().explain(r"E:\vms\test.vdi");
        assert_eq!(other_vm.rule.as_deref(), Some("vm-disk"));
    }

    #[test]
    fn system_files() {
        let drive = std::env::var("SystemDrive").unwrap();
        assert_eq!(ctx().explain(&format!(r"{drive}\pagefile.sys")).verdict, Verdict::System);
        let win = std::env::var("SystemRoot").unwrap();
        assert_eq!(ctx().explain(&format!(r"{win}\System32\ntoskrnl.exe")).verdict, Verdict::System);
        assert_eq!(ctx().explain(&format!(r"{win}\Installer\2fab2f.msi")).rule.as_deref(), Some("windows-installer"));
    }

    #[test]
    fn owner_program_detected_before_generic() {
        let p = Program {
            id: "x".into(),
            name: "Diablo II Resurrected".into(),
            publisher: "Blizzard".into(),
            version: String::new(),
            bytes: 0,
            install_date: String::new(),
            location: r"C:\Program Files (x86)\Diablo II Resurrected".into(),
        };
        let c = Context::new(vec![p]);
        let e = c.explain(r"C:\Program Files (x86)\Diablo II Resurrected\Data\data\data.016");
        assert_eq!((e.verdict, e.source), (Verdict::Uninstall, Source::Program));
        assert!(e.what.en.contains("Diablo II Resurrected"));
    }

    #[test]
    fn modpack_instance_named() {
        let e = ctx().explain(&profile(r"curseforge\minecraft\Instances\Cobblemon Academy (Legacy)\mods\x.jar"));
        assert_eq!((e.verdict, e.rule.as_deref()), (Verdict::Uninstall, Some("curseforge-instance")));
        assert!(e.what.en.contains("Cobblemon Academy (Legacy)"), "{}", e.what.en);
    }

    #[test]
    fn unknown_stays_unknown() {
        let e = ctx().explain(r"Z:\something\weird.xyz");
        assert_eq!(e.verdict, Verdict::Unknown);
    }

    #[test]
    fn knowledge_is_valid() {
        let all = rules();
        let mut ids: Vec<&str> = all.iter().map(|r| r.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), all.len(), "ids en double");
        let mut seen_generic = false;
        for r in all {
            assert!(!r.patterns.is_empty(), "{}", r.id);
            // Les règles générales sont regroupées après les précises (lisibilité du fichier).
            assert!(
                !seen_generic || r.generic,
                "{} : règle précise après une générale",
                r.id
            );
            seen_generic |= r.generic;
            for p in &r.patterns {
                assert!(p.starts_with('%') || p.starts_with("**\\") || p.starts_with("?:\\"), "{} : {p}", r.id);
                assert!(!p.chars().any(char::is_control), "{} : {p:?}", r.id);
                assert!(catalog::expand_env(p).is_some() || p.contains("%PUBLIC%"), "{} : variable inconnue dans {p}", r.id);
            }
            for t in [&r.what, &r.consequence, &r.howto] {
                for s in [&t.en, &t.fr] {
                    assert!(!s.trim().is_empty(), "{} : texte vide", r.id);
                    assert!(!s.chars().any(char::is_control), "{} : caractère de contrôle", r.id);
                    assert!(s.chars().count() <= 400, "{} : texte trop long", r.id);
                }
            }
            if let Some(c) = &r.cleaner {
                assert!(catalog::get(c).is_some(), "{} : nettoyage inconnu {c}", r.id);
            }
            // Jamais « supprimable » pour une racine large.
            if r.verdict == Verdict::Safe {
                for p in &r.patterns {
                    let segments = p.split('\\').filter(|s| !s.is_empty()).count();
                    assert!(segments >= 2, "{} : {p} trop large pour « safe »", r.id);
                }
            }
        }
    }

    /// Sur la vraie machine : `cargo test --release knowledge::tests::real -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_top_files() {
        let progress = crate::scan::Progress::default();
        let r = crate::scan::scan(&[std::path::PathBuf::from("C:\\")], &std::sync::atomic::AtomicBool::new(false), &progress);
        let paths: Vec<String> = r.top_files.iter().chain(&r.top_dirs).take(120).map(|i| i.path.clone()).collect();
        for e in explain_all(&paths) {
            println!("{:<9?} {:<22} {}", e.verdict, e.rule.as_deref().or(e.cleaner.as_deref()).unwrap_or("-"), e.path);
        }
    }

    /// Verdicts de gros dossiers courants chez d'autres utilisateurs, avec les seules règles (sans catalogue ni programmes).
    /// Une nouvelle règle ne peut pas changer l'un d'eux sans que ce test casse (ex. `C:\Windows\Installer` en « safe »).
    /// Pour régénérer la liste après un changement voulu : `explain_list` avec `KLEANER_PATHS`.
    #[test]
    fn common_paths_keep_their_verdict() {
        const EXPECTED: &[(&str, Verdict)] = &[
        (r"C:\Windows\Installer", Verdict::System),
        (r"C:\ProgramData\Package Cache", Verdict::Breaks),
        (r"C:\Windows\SoftwareDistribution\Download", Verdict::System),
        (r"C:\$WinREAgent", Verdict::System),
        (r"C:\Windows\LiveKernelReports", Verdict::System),
        (r"C:\Windows\Logs\CBS", Verdict::System),
        (r"C:\Windows\Prefetch", Verdict::System),
        (r"C:\Windows\Temp", Verdict::System),
        (r"C:\Windows\System32\DriverStore\FileRepository", Verdict::System),
        (r"C:\Windows\assembly", Verdict::System),
        (r"C:\Windows\Microsoft.NET", Verdict::System),
        (r"C:\Windows\Downloaded Program Files", Verdict::System),
        (r"C:\ProgramData\Microsoft\Windows\WER", Verdict::Breaks),
        (r"C:\ProgramData\NVIDIA Corporation\Downloader", Verdict::Breaks),
        (r"C:\Program Files\NVIDIA Corporation\Installer2", Verdict::Uninstall),
        (r"C:\Program Files\WindowsApps", Verdict::System),
        (r"C:\Program Files\ModifiableWindowsApps", Verdict::Uninstall),
        (r"C:\XboxGames", Verdict::Uninstall),
        (r"C:\Riot Games", Verdict::Uninstall),
        (r"C:\Program Files\Epic Games\Fortnite", Verdict::Uninstall),
        (r"C:\Program Files (x86)\Steam\steamapps\shadercache", Verdict::Safe),
        (r"C:\Program Files (x86)\Steam\steamapps\workshop", Verdict::Breaks),
        (r"C:\Program Files (x86)\Steam\steamapps\downloading", Verdict::Cleanup),
        (r"C:\hiberfil.sys", Verdict::Cleanup),
        (r"C:\pagefile.sys", Verdict::System),
        (r"C:\swapfile.sys", Verdict::System),
        (r"C:\DumpStack.log.tmp", Verdict::Safe),
        (r"C:\Windows.old", Verdict::Cleanup),
        (r"C:\$Windows.~BT", Verdict::Cleanup),
        (r"C:\$Windows.~WS", Verdict::Cleanup),
        (r"C:\ESD", Verdict::Unknown),
        (r"C:\Intel", Verdict::Unknown),
        (r"C:\AMD", Verdict::Safe),
        (r"C:\SWSetup", Verdict::Unknown),
        (r"C:\Drivers", Verdict::Unknown),
        (r"C:\Recovery", Verdict::System),
        (r"C:\System Volume Information", Verdict::System),
        (r"C:\$Recycle.Bin", Verdict::Cleanup),
        (r"%LOCALAPPDATA%\NVIDIA\DXCache", Verdict::Breaks),
        (r"%LOCALAPPDATA%\NVIDIA\GLCache", Verdict::Breaks),
        (r"%LOCALAPPDATA%\AMD\DxCache", Verdict::Breaks),
        (r"%LOCALAPPDATA%\D3DSCache", Verdict::Breaks),
        (r"%LOCALAPPDATA%\CrashDumps", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Temp", Verdict::Safe),
        (r"%LOCALAPPDATA%\Microsoft\Windows\INetCache", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Microsoft\Windows\Explorer", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Microsoft\Outlook\mail.ost", Verdict::Cleanup),
        (r"%USERPROFILE%\Documents\Outlook Files\archive.pst", Verdict::Personal),
        (r"%LOCALAPPDATA%\Microsoft\OneDrive\logs", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Packages\MSTeams_8wekyb3d8bbwe", Verdict::Breaks),
        (r"%APPDATA%\Microsoft\Teams", Verdict::Safe),
        (r"%APPDATA%\Zoom", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Packages\5319275A.WhatsAppDesktop_cv1g1gvanyjgm", Verdict::Personal),
        (r"%APPDATA%\Telegram Desktop\tdata", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Spotify\Data", Verdict::Cleanup),
        (r"%APPDATA%\discord\Cache", Verdict::Breaks),
        (r"%APPDATA%\Apple Computer\MobileSync\Backup", Verdict::Personal),
        (r"%USERPROFILE%\Apple\MobileSync\Backup", Verdict::Personal),
        (r"%USERPROFILE%\iCloudDrive", Verdict::Personal),
        (r"%USERPROFILE%\Pictures\iCloud Photos", Verdict::Personal),
        (r"%LOCALAPPDATA%\Google\Chrome\User Data\Default\Service Worker\CacheStorage", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Microsoft\Edge\User Data\Default\Cache", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Mozilla\Firefox\Profiles\abc.default\cache2", Verdict::Breaks),
        (r"%LOCALAPPDATA%\BraveSoftware\Brave-Browser\User Data\Default\Cache", Verdict::Breaks),
        (r"%LOCALAPPDATA%\JetBrains", Verdict::Cleanup),
        (r"%USERPROFILE%\.m2\repository", Verdict::Breaks),
        (r"%USERPROFILE%\.gradle\caches", Verdict::Breaks),
        (r"%USERPROFILE%\.nuget\packages", Verdict::Cleanup),
        (r"%LOCALAPPDATA%\pip\cache", Verdict::Breaks),
        (r"%LOCALAPPDATA%\npm-cache", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Yarn\Cache", Verdict::Cleanup),
        (r"%LOCALAPPDATA%\pnpm\store", Verdict::Cleanup),
        (r"%USERPROFILE%\.cargo\registry", Verdict::Safe),
        (r"%USERPROFILE%\go\pkg\mod", Verdict::Cleanup),
        (r"%LOCALAPPDATA%\Docker", Verdict::Breaks),
        (r"%USERPROFILE%\.docker", Verdict::Breaks),
        (r"%USERPROFILE%\Videos\Captures", Verdict::Personal),
        (r"%USERPROFILE%\Videos\NVIDIA", Verdict::Personal),
        (r"%USERPROFILE%\Videos\Radeon ReLive", Verdict::Personal),
        (r"%APPDATA%\Adobe\Common\Media Cache Files", Verdict::Safe),
        (r"%APPDATA%\Adobe\Common\Peak Files", Verdict::Safe),
        (r"%LOCALAPPDATA%\Adobe", Verdict::Breaks),
        (r"%APPDATA%\Blackmagic Design\DaVinci Resolve", Verdict::Breaks),
        (r"%USERPROFILE%\Documents\My Games", Verdict::Personal),
        (r"%USERPROFILE%\Saved Games", Verdict::Personal),
        (r"%LOCALAPPDATA%\EpicGamesLauncher\Saved\webcache", Verdict::Safe),
        (r"%LOCALAPPDATA%\Battle.net", Verdict::Breaks),
        (r"%LOCALAPPDATA%\FortniteGame\Saved", Verdict::Breaks),
        (r"%APPDATA%\.minecraft", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Packages\Microsoft.MinecraftUWP_8wekyb3d8bbwe", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Roblox", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Microsoft\Windows\Temporary Internet Files", Verdict::Breaks),
        (r"%USERPROFILE%\OneDrive", Verdict::Personal),
        (r"%USERPROFILE%\Dropbox", Verdict::Personal),
        (r"%USERPROFILE%\Google Drive", Verdict::Personal),
        (r"%LOCALAPPDATA%\Google\DriveFS", Verdict::Breaks),
        (r"%USERPROFILE%\VirtualBox VMs", Verdict::Personal),
        (r"%USERPROFILE%\.android\avd", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Android\Sdk", Verdict::Cleanup),
        (r"%USERPROFILE%\.ollama\models", Verdict::Cleanup),
        (r"%USERPROFILE%\.cache\huggingface", Verdict::Cleanup),
        (r"%USERPROFILE%\.lmstudio\models", Verdict::Cleanup),
        (r"%USERPROFILE%\anaconda3", Verdict::Uninstall),
        (r"%USERPROFILE%\miniconda3\pkgs", Verdict::Cleanup),
        (r"%LOCALAPPDATA%\Unity\cache", Verdict::Safe),
        (r"%LOCALAPPDATA%\UnrealEngine", Verdict::Breaks),
        (r"%USERPROFILE%\Documents\Unreal Projects\Game\DerivedDataCache", Verdict::Safe),
        (r"%LOCALAPPDATA%\Microsoft\VisualStudio", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Temp\WinGet", Verdict::Safe),
        (r"%LOCALAPPDATA%\Packages\Microsoft.Windows.Photos_8wekyb3d8bbwe", Verdict::Breaks),
        (r"%LOCALAPPDATA%\Packages\Microsoft.ZuneVideo_8wekyb3d8bbwe", Verdict::Breaks),
        (r"%PROGRAMDATA%\Microsoft\Windows Defender\Scans", Verdict::Breaks),
        (r"%PROGRAMDATA%\Microsoft\Search\Data", Verdict::Cleanup),
        (r"%PROGRAMDATA%\Microsoft\Windows\DeliveryOptimization", Verdict::Breaks),
        (r"C:\Windows\SysWOW64", Verdict::System),
        (r"C:\Windows\WinSxS", Verdict::System),
        (r"C:\Windows\Fonts", Verdict::System),
        (r"C:\Windows\Panther", Verdict::System),
        (r"C:\Windows\memory.dmp", Verdict::Safe),
        (r"C:\Windows\Minidump", Verdict::Safe),
        (r"%USERPROFILE%\anaconda3\pkgs", Verdict::Cleanup),
        (r"%LOCALAPPDATA%\Packages\MSTeams_8wekyb3d8bbwe\LocalCache\Microsoft\MSTeams", Verdict::Safe),
        (r"%USERPROFILE%\.cargo\bin", Verdict::Breaks),
        (r"%LOCALAPPDATA%\go-build", Verdict::Cleanup),
        (r"%LOCALAPPDATA%\Spotify\Storage", Verdict::Cleanup),
        (r"D:\XboxGames", Verdict::Uninstall),
        (r"%LOCALAPPDATA%\EpicGamesLauncher\Saved\webcache_4430", Verdict::Safe),
        ];
        let expand = |s: &str| ["USERPROFILE", "LOCALAPPDATA", "APPDATA", "PROGRAMDATA"]
            .iter()
            .fold(s.to_string(), |acc, v| acc.replace(&format!("%{v}%"), &std::env::var(v).unwrap()));
        let wrong: Vec<String> = EXPECTED
            .iter()
            .filter_map(|(p, want)| {
                let got = ctx().explain(&expand(p)).verdict;
                (got != *want).then(|| format!("{p} : {got:?} au lieu de {want:?}"))
            })
            .collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Verdicts d'une liste de chemins (un par ligne, `%VAR%` développés) : `KLEANER_PATHS=<fichier> cargo test --release
    /// knowledge::tests::explain_list -- --ignored --nocapture`. Pour trouver les « inconnus » avant d'écrire des règles.
    #[test]
    #[ignore]
    fn explain_list() {
        let text = std::fs::read_to_string(std::env::var("KLEANER_PATHS").expect("KLEANER_PATHS")).unwrap();
        let expand = |l: &str| {
            let mut s = l.trim().to_string();
            while let Some(a) = s.find('%') {
                let Some(b) = s[a + 1..].find('%') else { break };
                let v = std::env::var(&s[a + 1..a + 1 + b]).unwrap_or_default();
                s.replace_range(a..a + 2 + b, &v);
            }
            s
        };
        let paths: Vec<String> = text.lines().filter(|l| !l.trim().is_empty()).map(expand).collect();
        for e in explain_all(&paths) {
            println!("{:<9?} {:<22} {}", e.verdict, e.rule.as_deref().or(e.cleaner.as_deref()).unwrap_or("-"), e.path);
        }
    }
}
