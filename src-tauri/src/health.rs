//! Bilan de santé et de sécurité : lecture seule. Kleaner ne change aucun réglage de Windows : chaque alerte
//! renvoie vers l'écran Windows qui la règle. Ce n'est pas un antivirus.

use crate::catalog::Text;
use crate::scan::{self, DriveKind};
use crate::system::{self, ps_json};
use serde::{Deserialize, Serialize};
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};

/// Pages Windows que Kleaner sait ouvrir (liste fermée : l'interface n'envoie jamais d'adresse libre).
pub const PAGES: [&str; 8] = [
    "ms-settings:windowsupdate",
    "ms-settings:windowsdefender",
    "windowsdefender://network",
    "ms-settings:deviceencryption",
    "ms-settings:powersleep",
    "ms-settings:storagesense",
    "ms-settings:recovery",
    "windowsdefender://devicesecurity",
];

#[derive(Serialize, Clone, Debug)]
pub struct HealthItem {
    pub id: &'static str,
    /// system, disk ou security.
    pub group: &'static str,
    /// ok, warn, bad, info ou unknown.
    pub status: &'static str,
    pub title: Text,
    pub detail: Text,
    /// Page Windows qui règle le problème (une entrée de `PAGES`).
    pub fix: Option<&'static str>,
}

#[derive(Serialize, Clone, Debug)]
pub struct HealthReport {
    pub items: Vec<HealthItem>,
    pub elevated: bool,
}

fn t(en: impl Into<String>, fr: impl Into<String>) -> Text {
    Text::new(en, fr)
}

fn item(id: &'static str, group: &'static str, status: &'static str, title: Text, detail: Text, fix: Option<&'static str>) -> HealthItem {
    HealthItem { id, group, status, title, detail, fix }
}

fn hklm_key(path: &str) -> Option<RegKey> {
    RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(path, KEY_READ).ok()
}

fn hklm_dword(path: &str, name: &str) -> Option<u32> {
    hklm_key(path)?.get_value::<u32, _>(name).ok()
}

fn hklm_string(path: &str, name: &str) -> Option<String> {
    hklm_key(path)?.get_value::<String, _>(name).ok()
}

// ---------- Jours (sans dépendance) ----------

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// « 2027-10-12 » → jours depuis 1970.
fn iso_days(s: &str) -> Option<i64> {
    let mut p = s.split('-').map(|x| x.parse::<i64>().ok());
    Some(days_from_civil(p.next()??, p.next()??, p.next()??))
}

fn today_days() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| (d.as_secs() / 86_400) as i64)
}

// ---------- Disques ----------

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct DiskRow {
    name: String,
    media: String,
    health: String,
    wear: i64,
    temp: i64,
    hours: i64,
}

fn disks() -> Vec<HealthItem> {
    let rows: Vec<DiskRow> = ps_json(
        r#"ConvertTo-Json -Compress -InputObject @(Get-PhysicalDisk -ErrorAction SilentlyContinue | ForEach-Object {
          $c = $_ | Get-StorageReliabilityCounter -ErrorAction SilentlyContinue;
          [pscustomobject]@{ Name = $_.FriendlyName; Media = "$($_.MediaType)"; Health = "$($_.HealthStatus)";
            Wear = if ($c -and $null -ne $c.Wear) { [int]$c.Wear } else { -1 };
            Temp = if ($c -and $null -ne $c.Temperature) { [int]$c.Temperature } else { -1 };
            Hours = if ($c -and $null -ne $c.PowerOnHours) { [int64]$c.PowerOnHours } else { -1 } } })"#,
    )
    .unwrap_or_default();
    rows.into_iter().map(disk_item).collect()
}

fn disk_item(d: DiskRow) -> HealthItem {
    // Gabarits traduits (texts/<langue>.json), assemblés langue par langue.
    let mut parts: Vec<Text> = Vec::new();
    if d.wear >= 0 {
        parts.push(t("wear {n}%", "usure {n} %").with(&[("n", &d.wear.to_string())]));
    }
    if d.temp > 0 {
        parts.push(t("{n} °C", "{n} °C").with(&[("n", &d.temp.to_string())]));
    }
    if d.hours >= 0 {
        parts.push(t("{n} h powered on", "{n} h de fonctionnement").with(&[("n", &d.hours.to_string())]));
    }
    let status = if d.health != "Healthy" && !d.health.is_empty() || d.wear >= 90 || d.temp >= 75 {
        "bad"
    } else if d.wear >= 70 || d.temp >= 60 {
        "warn"
    } else if d.health.is_empty() {
        "unknown"
    } else {
        "ok"
    };
    let health = if d.health.is_empty() { "unknown".to_string() } else { d.health.clone() };
    let detail = match parts.split_first() {
        Some((first, rest)) => {
            let list = rest.iter().fold(first.clone(), |a, b| a.join(b, |x, y| format!("{x}, {y}")));
            t("Health: {health}, {list}.", "État : {health}, {list}.").join(&list, |s, l| s.replace("{list}", l))
        }
        None => t(
            "Health: {health}. Run Kleaner as administrator to read wear and temperature.",
            "État : {health}. Lance Kleaner en administrateur pour lire l’usure et la température.",
        ),
    }
    .with(&[("health", &health)]);
    item(
        "disk",
        "disk",
        status,
        t("Disk {name} ({media})", "Disque {name} ({media})").with(&[("name", &d.name), ("media", &d.media)]),
        detail,
        None,
    )
}

fn space() -> Vec<HealthItem> {
    scan::drives()
        .into_iter()
        .filter(|d| d.kind == DriveKind::Fixed && d.total > 0)
        .map(|d| space_item(&d.root, d.free, d.total))
        .collect()
}

fn space_item(root: &str, free: u64, total: u64) -> HealthItem {
    let pct = free * 100 / total;
    let status = if pct < 5 { "bad" } else if pct < 10 { "warn" } else { "ok" };
    let gb = free as f64 / 1e9;
    item(
        "space",
        "disk",
        status,
        t("Free space on {root}", "Espace libre sur {root}").with(&[("root", root)]),
        t(
            "{gb} GB free ({pct}%). Windows slows down and cannot update below about 10%.",
            "{gb} Go libres ({pct} %). Sous 10 % environ, Windows ralentit et ne peut plus se mettre à jour.",
        )
        .with(&[("gb", &format!("{gb:.1}")), ("pct", &pct.to_string())]),
        (status != "ok").then_some("ms-settings:storagesense"),
    )
}

// ---------- Batterie, plantages ----------

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Battery {
    full: i64,
    design: i64,
}

fn battery() -> Option<HealthItem> {
    battery_item(ps_json(
        r#"$f = Get-CimInstance -Namespace root\wmi -ClassName BatteryFullChargedCapacity -ErrorAction SilentlyContinue | Select-Object -First 1;
        $s = Get-CimInstance -Namespace root\wmi -ClassName BatteryStaticData -ErrorAction SilentlyContinue | Select-Object -First 1;
        ConvertTo-Json -Compress -InputObject ([pscustomobject]@{ Full = [int64]$f.FullChargedCapacity; Design = [int64]$s.DesignedCapacity })"#,
    )
    .ok()?)
}

/// PC sans batterie : capacités à 0, rien à afficher.
fn battery_item(b: Battery) -> Option<HealthItem> {
    if b.design <= 0 || b.full <= 0 {
        return None;
    }
    let pct = (b.full * 100 / b.design).min(100);
    let status = if pct < 40 { "bad" } else if pct < 60 { "warn" } else { "ok" };
    Some(item(
        "battery",
        "system",
        status,
        t("Battery", "Batterie"),
        t(
            "It now holds {pct}% of its original capacity. Below 60% a replacement is worth considering.",
            "Elle ne tient plus que {pct} % de sa capacité d’origine. Sous 60 %, un remplacement se justifie.",
        )
        .with(&[("pct", &pct.to_string())]),
        None,
    ))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct CrashApp {
    name: String,
    count: u64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Crashes {
    apps: Vec<CrashApp>,
    bsod: u64,
}

fn crashes() -> Vec<HealthItem> {
    crash_items(ps_json(
        r#"$since = (Get-Date).AddDays(-30);
        $apps = @(Get-WinEvent -FilterHashtable @{ LogName = 'Application'; Id = 1000; StartTime = $since } -MaxEvents 1000 -ErrorAction SilentlyContinue |
          ForEach-Object { $_.Properties[0].Value } | Group-Object | Sort-Object Count -Descending | Select-Object -First 5 |
          ForEach-Object { [pscustomobject]@{ Name = $_.Name; Count = $_.Count } });
        $bsod = @(Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-WER-SystemErrorReporting'; Id = 1001; StartTime = $since } -ErrorAction SilentlyContinue).Count;
        ConvertTo-Json -Compress -Depth 4 -InputObject ([pscustomobject]@{ Apps = $apps; Bsod = [int]$bsod })"#,
    )
    .unwrap_or_default())
}

fn crash_items(c: Crashes) -> Vec<HealthItem> {
    let mut out = Vec::new();
    out.push(item(
        "bsod",
        "system",
        match c.bsod {
            0 => "ok",
            1..=2 => "warn",
            _ => "bad",
        },
        t("Blue screens (30 days)", "Écrans bleus (30 jours)"),
        if c.bsod == 0 {
            t("None in the last 30 days.", "Aucun ces 30 derniers jours.")
        } else {
            t(
                "{count} in the last 30 days. Update your drivers (Updates tab) and check the disk and memory.",
                "{count} ces 30 derniers jours. Mets à jour les pilotes (onglet Mises à jour), vérifie le disque et la mémoire.",
            )
            .with(&[("count", &c.bsod.to_string())])
        },
        None,
    ));
    let top = c.apps.first();
    let list = c.apps.iter().map(|a| format!("{} ×{}", a.name, a.count)).collect::<Vec<_>>().join(", ");
    out.push(item(
        "app-crashes",
        "system",
        if top.is_some_and(|a| a.count >= 10) { "warn" } else { "ok" },
        t("Application crashes (30 days)", "Plantages d’applications (30 jours)"),
        if c.apps.is_empty() {
            t("No application crash recorded.", "Aucun plantage d’application enregistré.")
        } else {
            t(
                "Most frequent: {list}. A program that crashes often should be updated or reinstalled.",
                "Les plus fréquents : {list}. Un programme qui plante souvent est à mettre à jour ou à réinstaller.",
            )
            .with(&[("list", &list)])
        },
        None,
    ));
    out
}

// ---------- Système ----------

fn reboot_pending() -> HealthItem {
    let pending = ["SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Component Based Servicing\\RebootPending", "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WindowsUpdate\\Auto Update\\RebootRequired"]
        .iter()
        .any(|p| RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(p, KEY_READ).is_ok());
    item(
        "reboot",
        "system",
        if pending { "warn" } else { "ok" },
        t("Restart pending", "Redémarrage en attente"),
        if pending {
            t("Windows is waiting for a restart to finish installing updates.", "Windows attend un redémarrage pour terminer l’installation de mises à jour.")
        } else {
            t("Nothing is waiting for a restart.", "Rien n’attend un redémarrage.")
        },
        pending.then_some("ms-settings:windowsupdate"),
    )
}

fn uptime_and_memory() -> Vec<HealthItem> {
    use windows_sys::Win32::System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let days = unsafe { GetTickCount64() } / 86_400_000;
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    let ok = unsafe { GlobalMemoryStatusEx(&mut m) } != 0;
    let mut out = vec![item(
        "uptime",
        "system",
        if days >= 30 { "warn" } else { "ok" },
        t("Time since last restart", "Durée depuis le dernier redémarrage"),
        t(
            "{days} days. A restart finishes pending updates and frees leaked memory.",
            "{days} jours. Un redémarrage termine les mises à jour en attente et libère la mémoire.",
        )
        .with(&[("days", &days.to_string())]),
        None,
    )];
    if ok {
        let load = m.dwMemoryLoad;
        out.push(item(
            "memory",
            "system",
            if load >= 90 { "warn" } else { "ok" },
            t("Memory in use", "Mémoire utilisée"),
            t(
                "{load}% of {total} GB right now. Close heavy programs if it stays above 90%.",
                "{load} % de {total} Go en ce moment. Ferme les programmes lourds si ça reste au-dessus de 90 %.",
            )
            .with(&[("load", &load.to_string()), ("total", &format!("{:.0}", m.ullTotalPhys as f64 / 1e9))]),
            None,
        ));
    }
    out
}

fn power_plan() -> Option<HealthItem> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new(crate::system::tool("powercfg.exe")).arg("/getactivescheme").creation_flags(crate::system::CREATE_NO_WINDOW).output().ok()?;
    power_item(&String::from_utf8_lossy(&out.stdout).to_lowercase())
}

/// Mode reconnu à son identifiant (le nom est traduit) ; mode ajouté par un fabricant : rien.
fn power_item(text: &str) -> Option<HealthItem> {
    let (name, saver) = if text.contains("a1841308-3541-4fab-bc81-f71556f20b4a") {
        (t("Power saver", "Économie d’énergie"), true)
    } else if text.contains("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c") {
        (t("High performance", "Performances élevées"), false)
    } else if text.contains("381b4222-f694-41f0-9685-ff5bb260df2e") {
        (t("Balanced", "Utilisation normale"), false)
    } else {
        return None;
    };
    Some(item(
        "power",
        "system",
        if saver { "info" } else { "ok" },
        t("Power plan", "Mode d’alimentation"),
        if saver {
            t(
                "{name}: the processor is slowed down. Choose Balanced if the PC feels slow.",
                "{name} : le processeur est bridé. Choisis « Utilisation normale » si le PC paraît lent.",
            )
            .join(&name, |s, n| s.replace("{name}", n))
        } else {
            name.map(|s| format!("{s}."))
        },
        saver.then_some("ms-settings:powersleep"),
    ))
}

fn support() -> Option<HealthItem> {
    let end = system::support_end(system::windows_build(), &system::windows_edition())?;
    Some(support_item(end, iso_days(end)? - today_days()))
}

fn support_item(end: &str, left: i64) -> HealthItem {
    let status = if left < 0 { "bad" } else if left < 180 { "warn" } else { "ok" };
    item(
        "support",
        "security",
        status,
        t("Windows support", "Support de Windows"),
        if left < 0 {
            t("Security updates stopped on {end}. Move to a supported version of Windows.", "Les mises à jour de sécurité se sont arrêtées le {end}. Passe à une version de Windows encore prise en charge.")
                .with(&[("end", end)])
        } else {
            t("Security updates until {end} ({left} days).", "Mises à jour de sécurité jusqu’au {end} ({left} jours).")
                .with(&[("end", end), ("left", &left.to_string())])
        },
        (status != "ok").then_some("ms-settings:windowsupdate"),
    )
}

fn last_update() -> Option<HealthItem> {
    let secs: Option<i64> = ps_json(
        r#"$h = Get-HotFix -ErrorAction SilentlyContinue | Where-Object { $_.InstalledOn } | Sort-Object InstalledOn -Descending | Select-Object -First 1;
        if ($h) { [DateTimeOffset]::new($h.InstalledOn).ToUnixTimeSeconds() } else { 'null' }"#,
    )
    .ok()?;
    Some(update_item(today_days() - secs? / 86_400))
}

fn update_item(days: i64) -> HealthItem {
    item(
        "last-update",
        "security",
        if days > 90 { "warn" } else { "ok" },
        t("Latest Windows update installed", "Dernière mise à jour Windows installée"),
        t("{days} days ago. Security updates arrive about every month.", "Il y a {days} jours. Les mises à jour de sécurité arrivent environ chaque mois.")
            .with(&[("days", &days.to_string())]),
        (days > 90).then_some("ms-settings:windowsupdate"),
    )
}

// ---------- Sécurité ----------

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Av {
    name: String,
    on: bool,
    current: bool,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Protection {
    av: Vec<Av>,
    /// Pare-feu : « Domain=True,Private=True,Public=False ».
    firewall: Vec<String>,
    /// 1 actif, 2 inactif, 3 en cours, 5 suspendu… ; -1 inconnu.
    bitlocker: i64,
    tpm: String,
}

fn protection() -> Vec<HealthItem> {
    let p: Protection = ps_json(
        r#"$av = @(Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntivirusProduct -ErrorAction SilentlyContinue | ForEach-Object {
          [pscustomobject]@{ Name = $_.displayName; On = ((($_.productState -shr 12) -band 0xF) -eq 1); Current = ((($_.productState -shr 4) -band 0xF) -eq 0) } });
        $fw = @(Get-NetFirewallProfile -ErrorAction SilentlyContinue | ForEach-Object { "$($_.Name)=$($_.Enabled)" });
        $bl = try { [int](New-Object -ComObject Shell.Application).NameSpace("$env:SystemDrive\").Self.ExtendedProperty('System.Volume.BitLockerProtection') } catch { -1 };
        $tpm = try { $x = Get-CimInstance -Namespace 'root\cimv2\Security\MicrosoftTpm' -ClassName Win32_Tpm -ErrorAction Stop; if ($x -and $x.IsEnabled_InitialValue) { "on $($x.SpecVersion)" } else { 'off' } } catch { 'unknown' };
        ConvertTo-Json -Compress -Depth 4 -InputObject ([pscustomobject]@{ Av = $av; Firewall = $fw; Bitlocker = $bl; Tpm = $tpm })"#,
    )
    .unwrap_or(Protection { bitlocker: -1, ..Default::default() });
    let uac = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System";
    protection_items(
        p,
        Switches {
            uac: hklm_dword(uac, "EnableLUA"),
            prompt: hklm_dword(uac, "ConsentPromptBehaviorAdmin"),
            smartscreen: hklm_string(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer", "SmartScreenEnabled"),
            secure_boot: hklm_dword(r"SYSTEM\CurrentControlSet\Control\SecureBoot\State", "UEFISecureBootEnabled"),
        },
    )
}

/// Réglages lus dans le registre ; `None` : valeur absente.
#[derive(Default)]
struct Switches {
    uac: Option<u32>,
    prompt: Option<u32>,
    smartscreen: Option<String>,
    secure_boot: Option<u32>,
}

fn protection_items(p: Protection, sw: Switches) -> Vec<HealthItem> {
    let mut out = Vec::new();

    let names = p.av.iter().map(|a| a.name.clone()).collect::<Vec<_>>().join(", ");
    let active: Vec<&Av> = p.av.iter().filter(|a| a.on).collect();
    let (status, detail) = if p.av.is_empty() {
        ("unknown", t("Windows did not report any antivirus.", "Windows n’a signalé aucun antivirus."))
    } else if active.is_empty() {
        ("bad", t("{names}: protection is turned off.", "{names} : la protection est désactivée.").with(&[("names", &names)]))
    } else if active.iter().any(|a| !a.current) {
        ("warn", t("{names}: virus definitions are out of date.", "{names} : les définitions de virus ne sont pas à jour.").with(&[("names", &names)]))
    } else {
        ("ok", t("{names}: active and up to date.", "{names} : actif et à jour.").with(&[("names", &names)]))
    };
    out.push(item("antivirus", "security", status, t("Antivirus", "Antivirus"), detail, (status == "bad" || status == "warn").then_some("ms-settings:windowsdefender")));

    if !p.firewall.is_empty() {
        let off: Vec<&str> = p.firewall.iter().filter(|f| f.ends_with("=False")).map(|f| f.split('=').next().unwrap_or("")).collect();
        let status = if off.contains(&"Public") { "bad" } else if off.is_empty() { "ok" } else { "warn" };
        out.push(item(
            "firewall",
            "security",
            status,
            t("Firewall", "Pare-feu"),
            if off.is_empty() {
                t("On for every network profile.", "Activé pour tous les types de réseau.")
            } else {
                t("Turned off for: {list}.", "Désactivé pour : {list}.").with(&[("list", &off.join(", "))])
            },
            (status != "ok").then_some("windowsdefender://network"),
        ));
    }

    if let Some(lua) = sw.uac {
        let silent = sw.prompt == Some(0);
        let status = if lua == 0 { "bad" } else if silent { "warn" } else { "ok" };
        out.push(item(
            "uac",
            "security",
            status,
            t("User Account Control (UAC)", "Contrôle de compte d’utilisateur (UAC)"),
            match status {
                "bad" => t("Turned off: any program can change the system without asking. Search « Change User Account Control settings » in the Start menu.", "Désactivé : n’importe quel programme peut modifier le système sans demander. Cherche « Modifier les paramètres de contrôle de compte d’utilisateur » dans le menu Démarrer."),
                "warn" => t("Set to never notify. Search « Change User Account Control settings » in the Start menu.", "Réglé sur ne jamais avertir. Cherche « Modifier les paramètres de contrôle de compte d’utilisateur » dans le menu Démarrer."),
                _ => t("On: Windows asks before a program changes the system.", "Activé : Windows demande avant qu’un programme modifie le système."),
            },
            None,
        ));
    }

    if let Some(s) = sw.smartscreen {
        let off = s.eq_ignore_ascii_case("off");
        out.push(item(
            "smartscreen",
            "security",
            if off { "warn" } else { "ok" },
            t("SmartScreen", "SmartScreen"),
            if off {
                t("Off: downloaded programs are not checked against known threats.", "Désactivé : les programmes téléchargés ne sont pas comparés aux menaces connues.")
            } else {
                t("On: unknown downloaded programs trigger a warning.", "Activé : un programme téléchargé inconnu déclenche un avertissement.")
            },
            off.then_some("ms-settings:windowsdefender"),
        ));
    }

    let sb = sw.secure_boot;
    out.push(item(
        "secureboot",
        "security",
        match sb {
            Some(1) => "ok",
            Some(_) => "warn",
            None => "info",
        },
        t("Secure Boot", "Démarrage sécurisé (Secure Boot)"),
        match sb {
            Some(1) => t("On: only trusted software starts before Windows.", "Activé : seul un logiciel de confiance démarre avant Windows."),
            Some(_) => t("Off. It is turned on in the PC firmware (UEFI) settings.", "Désactivé. Il s’active dans les réglages du micrologiciel (UEFI) du PC."),
            None => t("Not available: this PC starts in legacy BIOS mode.", "Non disponible : ce PC démarre en mode BIOS classique."),
        },
        (sb == Some(0)).then_some("ms-settings:recovery"),
    ));

    out.push(item(
        "tpm",
        "security",
        if p.tpm.starts_with("on") { "ok" } else if p.tpm == "off" { "warn" } else { "unknown" },
        t("TPM security chip", "Puce de sécurité TPM"),
        if let Some(v) = p.tpm.strip_prefix("on ") {
            t("Present and enabled (version {v}).", "Présente et activée (version {v}).").with(&[("v", v)])
        } else if p.tpm == "off" {
            t("Missing or turned off in the firmware. Windows 11 requires it.", "Absente ou désactivée dans le micrologiciel. Windows 11 en a besoin.")
        } else {
            t("Reading it needs administrator rights.", "Sa lecture demande les droits administrateur.")
        },
        (p.tpm == "off").then_some("windowsdefender://devicesecurity"),
    ));

    out.push(item(
        "bitlocker",
        "security",
        match p.bitlocker {
            1 => "ok",
            5 => "warn",
            -1 => "unknown",
            _ => "info",
        },
        t("Drive encryption (BitLocker)", "Chiffrement du disque (BitLocker)"),
        match p.bitlocker {
            1 => t("System drive is encrypted: nobody can read it if the PC is stolen.", "Le disque système est chiffré : personne ne peut le lire si le PC est volé."),
            5 => t("Protection is suspended. Resume it in Windows settings.", "La protection est suspendue. Reprends-la dans les paramètres de Windows."),
            -1 => t("Could not be read.", "Lecture impossible."),
            3 | 4 => t("Encryption is in progress.", "Le chiffrement est en cours."),
            _ => t("Off. Worth turning on on a laptop; keep your recovery key safe.", "Désactivé. À activer sur un portable ; garde ta clé de récupération en lieu sûr."),
        },
        matches!(p.bitlocker, 5 | 0 | 2).then_some("ms-settings:deviceencryption"),
    ));
    out
}

pub fn report() -> HealthReport {
    let items = std::thread::scope(|s| {
        let jobs: Vec<std::thread::ScopedJoinHandle<Vec<HealthItem>>> = vec![
            s.spawn(disks),
            s.spawn(|| battery().into_iter().collect()),
            s.spawn(crashes),
            s.spawn(protection),
            s.spawn(|| last_update().into_iter().collect()),
            s.spawn(|| {
                let mut v = vec![reboot_pending()];
                v.extend(uptime_and_memory());
                v.extend(power_plan());
                v.extend(support());
                v.extend(space());
                v
            }),
        ];
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect::<Vec<_>>()
    });
    HealthReport { items, elevated: crate::elevation::is_elevated() }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Dism {
    state: String,
}

/// Contrôle d'intégrité des composants de Windows (lecture seule, droits admin) : `Repair-WindowsImage -CheckHealth`.
pub fn dism_check() -> Result<HealthItem, String> {
    if !crate::elevation::is_elevated() {
        return Err("Administrator rights are needed: relaunch Kleaner as administrator".into());
    }
    let d: Dism = ps_json(
        r#"ConvertTo-Json -Compress -InputObject ([pscustomobject]@{ State = "$((Repair-WindowsImage -Online -CheckHealth -ErrorAction Stop).ImageHealthState)" })"#,
    )?;
    Ok(dism_item(&d.state))
}

fn dism_item(state: &str) -> HealthItem {
    let (status, detail) = match state {
        "Healthy" => ("ok", t("No corruption found in the Windows component store.", "Aucune corruption trouvée dans le magasin de composants de Windows.")),
        "Repairable" => ("warn", t("Corruption found, and it can be repaired. In an administrator terminal: DISM /Online /Cleanup-Image /RestoreHealth, then sfc /scannow.", "Corruption trouvée, réparable. Dans un terminal administrateur : DISM /Online /Cleanup-Image /RestoreHealth, puis sfc /scannow.")),
        _ => ("bad", t("The component store cannot be repaired. A repair install of Windows may be needed.", "Le magasin de composants n’est pas réparable. Une réinstallation de réparation de Windows peut être nécessaire.")),
    };
    item("dism", "system", status, t("Windows files integrity (DISM)", "Intégrité des fichiers de Windows (DISM)"), detail, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_counted_in_days() {
        assert_eq!(iso_days("1970-01-01"), Some(0));
        assert_eq!(iso_days("2027-10-12").unwrap() - iso_days("2027-10-11").unwrap(), 1);
        assert_eq!(iso_days("2024-03-01").unwrap() - iso_days("2024-02-28").unwrap(), 2, "année bissextile");
        assert_eq!(iso_days("pas une date"), None);
    }

    #[test]
    fn every_fix_is_in_the_allowed_list() {
        for p in ["ms-settings:windowsupdate", "ms-settings:windowsdefender", "windowsdefender://network", "ms-settings:deviceencryption", "ms-settings:powersleep", "ms-settings:storagesense", "ms-settings:recovery", "windowsdefender://devicesecurity"] {
            assert!(PAGES.contains(&p), "{p}");
        }
    }

    /// Chaque état possible, dans les 8 langues : un statut connu, une page de la liste fermée, aucun `{gabarit}` oublié.
    fn readable(items: &[HealthItem]) {
        for i in items {
            assert!(["ok", "warn", "bad", "info", "unknown"].contains(&i.status), "{} : {}", i.id, i.status);
            assert!(["system", "disk", "security"].contains(&i.group), "{}", i.id);
            assert!(i.fix.is_none_or(|f| PAGES.contains(&f)), "{} : {:?}", i.id, i.fix);
            // Un titre identique à l'anglais (« Antivirus ») n'a pas de traduction à lui.
            assert_eq!(i.detail.more.len(), 6, "{} pas traduit partout : {}", i.id, i.detail.en);
            for text in [&i.title, &i.detail] {
                for s in [&text.en, &text.fr].into_iter().chain(text.more.values()) {
                    assert!(!s.trim().is_empty() && !s.contains('{') && !s.contains('}'), "{} : {s}", i.id);
                }
            }
        }
    }

    fn status(items: &[HealthItem], id: &str) -> &'static str {
        items.iter().find(|i| i.id == id).unwrap_or_else(|| panic!("pas de {id}")).status
    }

    #[test]
    fn disks_are_judged_on_health_wear_and_heat() {
        let d = |health: &str, wear, temp| DiskRow { name: "SSD".into(), media: "SSD".into(), health: health.into(), wear, temp, hours: 12 };
        for (row, want) in [
            (d("Healthy", 10, 40), "ok"),
            (d("Healthy", 75, 40), "warn"),
            (d("Healthy", 10, 62), "warn"),
            (d("Healthy", 95, 40), "bad"),
            (d("Healthy", 10, 80), "bad"),
            (d("Unhealthy", 0, 30), "bad"),
            (d("", -1, -1), "unknown"),
        ] {
            let i = disk_item(row);
            assert_eq!(i.status, want, "{}", i.detail.en);
            readable(&[i]);
        }
        let all = disk_item(d("Healthy", 10, 40)).detail;
        assert!(all.en.contains("10%") && all.en.contains("40") && all.en.contains("12 h"), "{}", all.en);
        let none = disk_item(DiskRow { hours: -1, ..d("Healthy", -1, -1) });
        assert!(none.detail.en.contains("administrator"), "sans droits admin : dit comment lire l'usure");
        readable(&[none]);
    }

    #[test]
    fn space_battery_and_support_have_thresholds() {
        let space = |free| space_item(r"C:\", free, 100);
        assert_eq!([space(4).status, space(9).status, space(10).status], ["bad", "warn", "ok"]);
        assert!(space(4).fix.is_some() && space(10).fix.is_none());
        readable(&[space(4), space(50)]);

        let battery = |full, design| battery_item(Battery { full, design });
        assert!(battery(0, 0).is_none() && battery(50, 0).is_none(), "PC fixe");
        assert_eq!([39, 59, 60].map(|n| battery(n, 100).unwrap().status), ["bad", "warn", "ok"]);
        assert!(battery(130, 100).unwrap().detail.en.contains("100%"), "batterie neuve : jamais plus de 100 %");
        readable(&[battery(39, 100).unwrap()]);

        assert_eq!([-1, 179, 180].map(|n| support_item("2027-10-12", n).status), ["bad", "warn", "ok"]);
        readable(&[support_item("2020-01-01", -1), support_item("2027-10-12", 400)]);
        assert_eq!([90, 91].map(|n| update_item(n).status), ["ok", "warn"]);
        readable(&[update_item(3), update_item(91)]);
    }

    #[test]
    fn crashes_and_blue_screens() {
        let app = |count| Crashes { apps: vec![CrashApp { name: "game.exe".into(), count }, CrashApp { name: "x.exe".into(), count: 1 }], bsod: 0 };
        let none = crash_items(Crashes::default());
        assert_eq!((status(&none, "bsod"), status(&none, "app-crashes")), ("ok", "ok"));
        assert_eq!([9, 10].map(|n| status(&crash_items(app(n)), "app-crashes")), ["ok", "warn"]);
        assert!(crash_items(app(3))[1].detail.en.contains("game.exe ×3, x.exe ×1"));
        assert_eq!([1, 2, 3].map(|bsod| status(&crash_items(Crashes { bsod, ..Default::default() }), "bsod")), ["warn", "warn", "bad"]);
        readable(&none);
        readable(&crash_items(Crashes { bsod: 2, ..app(12) }));
    }

    #[test]
    fn power_plans_are_known_by_id() {
        let i = |s: &str| power_item(s);
        assert_eq!(i("guid a1841308-3541-4fab-bc81-f71556f20b4a (économie)").unwrap().status, "info");
        for id in ["8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c", "381b4222-f694-41f0-9685-ff5bb260df2e"] {
            assert_eq!(i(id).unwrap().status, "ok");
            readable(&[i(id).unwrap()]);
        }
        readable(&[i("a1841308-3541-4fab-bc81-f71556f20b4a").unwrap()]);
        assert!(i("mode du fabricant").is_none());
    }

    #[test]
    fn protection_never_says_ok_when_something_is_off() {
        let av = |on, current| Av { name: "Defender".into(), on, current };
        let p = |av: Vec<Av>, off: &[&str], bitlocker, tpm: &str| Protection {
            av,
            firewall: ["Domain", "Private", "Public"].map(|n| format!("{n}={}", if off.contains(&n) { "False" } else { "True" })).into(),
            bitlocker,
            tpm: tpm.into(),
        };
        let sw = |uac, prompt, smart: &str, sb| Switches { uac: Some(uac), prompt: Some(prompt), smartscreen: Some(smart.into()), secure_boot: Some(sb) };

        let good = protection_items(p(vec![av(true, true)], &[], 1, "on 2.0"), sw(1, 5, "Warn", 1));
        assert_eq!(good.len(), 7);
        assert!(good.iter().all(|i| i.status == "ok" && i.fix.is_none()), "{good:?}");
        readable(&good);

        let bad = protection_items(p(vec![av(false, true)], &["Public"], 5, "off"), sw(0, 5, "Off", 0));
        for (id, want) in [("antivirus", "bad"), ("firewall", "bad"), ("uac", "bad"), ("smartscreen", "warn"), ("secureboot", "warn"), ("tpm", "warn"), ("bitlocker", "warn")] {
            assert_eq!(status(&bad, id), want, "{id}");
        }
        readable(&bad);

        let mixed = protection_items(p(vec![av(false, false), av(true, false)], &["Domain"], 3, "unknown"), sw(1, 0, "RequireAdmin", 1));
        assert_eq!((status(&mixed, "antivirus"), status(&mixed, "firewall"), status(&mixed, "uac")), ("warn", "warn", "warn"));
        readable(&mixed);

        // Rien de lisible : « inconnu », jamais « tout va bien ».
        let blind = protection_items(Protection { bitlocker: -1, ..Default::default() }, Switches::default());
        assert_eq!((status(&blind, "antivirus"), status(&blind, "tpm"), status(&blind, "bitlocker"), status(&blind, "secureboot")), ("unknown", "unknown", "unknown", "info"));
        assert!(!blind.iter().any(|i| ["firewall", "uac", "smartscreen"].contains(&i.id)));
        readable(&blind);
        for b in [0, 2, 4] {
            readable(&protection_items(p(vec![], &[], b, "off"), Switches::default()));
        }
    }

    #[test]
    fn dism_states() {
        assert_eq!(["Healthy", "Repairable", "NonRepairable", ""].map(|s| dism_item(s).status), ["ok", "warn", "bad", "bad"]);
        for s in ["Healthy", "Repairable", ""] {
            readable(&[dism_item(s)]);
        }
        if !crate::elevation::is_elevated() {
            assert!(dism_check().unwrap_err().contains("Administrator"));
        }
    }

    /// Le bilan entier sur cette machine (lecture seule).
    #[test]
    fn the_real_report_is_readable() {
        let items = report().items;
        for id in ["bsod", "antivirus", "secureboot", "reboot", "uptime", "memory", "space"] {
            assert!(items.iter().any(|i| i.id == id), "{id} absent");
        }
        readable(&items);
    }

    /// Sur la vraie machine : `cargo test --release health::tests::real -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real() {
        for i in report().items {
            println!("[{}] {:10} {:5} {} — {}", i.group, i.id, i.status, i.title.en, i.detail.en);
        }
    }
}
