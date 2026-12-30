//! Fenêtre et icône près de l'horloge. L'icône est là si Kleaner a démarré avec Windows (`--minimized`) ou si une tâche
//! de nettoyage est active : fermer la fenêtre laisse alors Kleaner tourner sans interface, « Quitter » le ferme vraiment.
//! La fenêtre (WebView2) n'est créée qu'à l'ouverture et disparaît à la fermeture : presque rien en mémoire au repos.
//! Rappel discret quand un disque fixe a moins de 10 % d'espace libre et, au plus une fois par mois, rappel de l'espace
//! que les nettoyages sûrs libéreraient (simple estimation). Seules les tâches activées par l'utilisateur nettoient (`tasks`).

use crate::catalog::{self, Level};
use crate::scan::{self, DriveKind};
use crate::{system, tasks};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);
const REMIND_AGAIN: Duration = Duration::from_secs(24 * 3600);
const MONTHLY: Duration = Duration::from_secs(30 * 24 * 3600);
/// En dessous, le rappel mensuel ne dérange personne.
const WORTH_IT: u64 = 1_000_000_000;

/// Textes de l'icône et du rappel, dans la langue de Windows (la langue choisie dans Kleaner vit dans la WebView).
struct Texts {
    open: &'static str,
    quit: &'static str,
    title: &'static str,
    /// « {drive} » et « {free} » remplacés.
    body: &'static str,
    safe_title: &'static str,
    /// « {size} » remplacé.
    safe_body: &'static str,
    /// Le même rappel quand une tâche nettoie déjà : « rien n'est supprimé sans toi » ne serait plus vrai.
    safe_body_tasks: &'static str,
    /// « {name} » et « {when} » remplacés.
    next: &'static str,
    paused: &'static str,
    pause: &'static str,
    resume: &'static str,
    quit_tasks: &'static str,
    /// Titre des notifications d'une tâche, « {name} » remplacé.
    task: &'static str,
    /// « {size} » remplacé.
    freed: &'static str,
    nothing: &'static str,
    failed: &'static str,
    off: &'static str,
    stays_title: &'static str,
    stays: &'static str,
}

fn texts() -> Texts {
    use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
    texts_for(unsafe { GetUserDefaultUILanguage() })
}

fn texts_for(lang: u16) -> Texts {
    match lang & 0x3ff {
        0x0c => Texts { next: "Prochaine tâche : {name}, {when}", paused: "Tâches en pause", pause: "Tout mettre en pause", resume: "Reprendre les tâches", quit_tasks: "Quitter (les tâches s'arrêtent)", task: "Tâche « {name} »", freed: "{size} libérés.", nothing: "Rien à supprimer cette fois.", failed: "Le nettoyage a échoué. Ouvre le Journal de Kleaner pour voir pourquoi.", off: "Désactivée après 3 échecs de suite. Ouvre Kleaner pour voir pourquoi.", stays_title: "Kleaner continue en arrière-plan", stays: "Tes tâches de nettoyage continuent. Pour tout arrêter : clic droit sur l'icône de Kleaner en bas à droite de l'écran, puis Quitter.", safe_body_tasks: "{size} peuvent encore partir sans risque, en plus de tes tâches. Ouvre Kleaner pour choisir.", open: "Ouvrir Kleaner", quit: "Quitter", title: "Disque presque plein", body: "{drive} : plus que {free} de libre. Ouvre Kleaner pour voir ce qui peut partir.", safe_title: "Place à libérer", safe_body: "{size} peuvent partir sans risque (caches, fichiers temporaires). Ouvre Kleaner pour choisir : rien n'est supprimé sans toi." },
        0x0a => Texts { next: "Próxima tarea: {name}, {when}", paused: "Tareas en pausa", pause: "Pausar todo", resume: "Reanudar las tareas", quit_tasks: "Salir (las tareas se detienen)", task: "Tarea «{name}»", freed: "{size} liberados.", nothing: "Nada que borrar esta vez.", failed: "La limpieza falló. Abre el Registro de Kleaner para ver por qué.", off: "Desactivada tras 3 fallos seguidos. Abre Kleaner para ver por qué.", stays_title: "Kleaner sigue en segundo plano", stays: "Tus tareas de limpieza continúan. Para detenerlo todo: clic derecho en el icono de Kleaner, abajo a la derecha de la pantalla, y Salir.", safe_body_tasks: "{size} más se pueden quitar sin riesgo, además de tus tareas. Abre Kleaner para elegir.", open: "Abrir Kleaner", quit: "Salir", title: "Disco casi lleno", body: "{drive}: solo quedan {free} libres. Abre Kleaner para ver qué se puede quitar.", safe_title: "Espacio para liberar", safe_body: "{size} se pueden quitar sin riesgo (cachés, archivos temporales). Abre Kleaner para elegir: no se borra nada sin ti." },
        0x07 => Texts { next: "Nächste Aufgabe: {name}, {when}", paused: "Aufgaben pausiert", pause: "Alle pausieren", resume: "Aufgaben fortsetzen", quit_tasks: "Beenden (Aufgaben stoppen)", task: "Aufgabe „{name}“", freed: "{size} freigegeben.", nothing: "Diesmal gab es nichts zu löschen.", failed: "Die Bereinigung ist fehlgeschlagen. Öffne das Protokoll in Kleaner, um den Grund zu sehen.", off: "Nach 3 Fehlern in Folge deaktiviert. Öffne Kleaner, um den Grund zu sehen.", stays_title: "Kleaner läuft im Hintergrund weiter", stays: "Deine Aufgaben laufen weiter. Zum Stoppen: Rechtsklick auf das Kleaner-Symbol unten rechts am Bildschirm, dann Beenden.", safe_body_tasks: "{size} können zusätzlich zu deinen Aufgaben gefahrlos weg. Öffne Kleaner zum Auswählen.", open: "Kleaner öffnen", quit: "Beenden", title: "Laufwerk fast voll", body: "{drive}: nur noch {free} frei. Öffne Kleaner, um zu sehen, was weg kann.", safe_title: "Platz zum Freigeben", safe_body: "{size} können gefahrlos weg (Caches, temporäre Dateien). Öffne Kleaner zum Auswählen: Ohne dich wird nichts gelöscht." },
        0x10 => Texts { next: "Prossima attività: {name}, {when}", paused: "Attività in pausa", pause: "Metti tutto in pausa", resume: "Riprendi le attività", quit_tasks: "Esci (le attività si fermano)", task: "Attività «{name}»", freed: "{size} liberati.", nothing: "Niente da eliminare questa volta.", failed: "La pulizia non è riuscita. Apri il Registro di Kleaner per vedere perché.", off: "Disattivata dopo 3 errori di fila. Apri Kleaner per vedere perché.", stays_title: "Kleaner continua in background", stays: "Le tue attività di pulizia continuano. Per fermare tutto: clic destro sull'icona di Kleaner in basso a destra sullo schermo, poi Esci.", safe_body_tasks: "Altri {size} possono andare via senza rischi, oltre alle tue attività. Apri Kleaner per scegliere.", open: "Apri Kleaner", quit: "Esci", title: "Disco quasi pieno", body: "{drive}: restano solo {free} liberi. Apri Kleaner per vedere cosa si può togliere.", safe_title: "Spazio da liberare", safe_body: "{size} possono andare via senza rischi (cache, file temporanei). Apri Kleaner per scegliere: nulla viene eliminato senza di te." },
        0x16 => Texts { next: "Próxima tarefa: {name}, {when}", paused: "Tarefas em pausa", pause: "Pausar tudo", resume: "Retomar as tarefas", quit_tasks: "Sair (as tarefas param)", task: "Tarefa “{name}”", freed: "{size} liberados.", nothing: "Nada para apagar desta vez.", failed: "A limpeza falhou. Abra o Registro do Kleaner para ver o motivo.", off: "Desativada após 3 falhas seguidas. Abra o Kleaner para ver o motivo.", stays_title: "O Kleaner continua em segundo plano", stays: "Suas tarefas de limpeza continuam. Para parar tudo: clique direito no ícone do Kleaner, no canto inferior direito da tela, e depois Sair.", safe_body_tasks: "Mais {size} podem sair sem risco, além das suas tarefas. Abra o Kleaner para escolher.", open: "Abrir o Kleaner", quit: "Sair", title: "Disco quase cheio", body: "{drive}: só restam {free} livres. Abra o Kleaner para ver o que pode sair.", safe_title: "Espaço para liberar", safe_body: "{size} podem sair sem risco (caches, arquivos temporários). Abra o Kleaner para escolher: nada é apagado sem você." },
        0x19 => Texts { next: "Следующая задача: {name}, {when}", paused: "Задачи приостановлены", pause: "Приостановить все", resume: "Возобновить задачи", quit_tasks: "Выйти (задачи остановятся)", task: "Задача «{name}»", freed: "Освобождено {size}.", nothing: "На этот раз удалять нечего.", failed: "Очистка не удалась. Откройте журнал Kleaner, чтобы узнать причину.", off: "Отключена после 3 ошибок подряд. Откройте Kleaner, чтобы узнать причину.", stays_title: "Kleaner продолжает работать в фоне", stays: "Задачи очистки продолжают работать. Чтобы остановить всё: правый клик по значку Kleaner внизу справа на экране, затем «Выйти».", safe_body_tasks: "Кроме ваших задач, можно без риска удалить ещё {size}. Откройте Kleaner, чтобы выбрать.", open: "Открыть Kleaner", quit: "Выйти", title: "Диск почти заполнен", body: "{drive}: свободно всего {free}. Откройте Kleaner, чтобы узнать, что можно удалить.", safe_title: "Можно освободить место", safe_body: "{size} можно удалить без риска (кэши, временные файлы). Откройте Kleaner, чтобы выбрать: без вас ничего не удаляется." },
        0x04 => Texts { next: "下一个任务：{name}，{when}", paused: "任务已暂停", pause: "全部暂停", resume: "继续任务", quit_tasks: "退出（任务将停止）", task: "任务“{name}”", freed: "已释放 {size}。", nothing: "这次没有可删除的内容。", failed: "清理失败。打开 Kleaner 的日志查看原因。", off: "连续失败 3 次后已关闭。打开 Kleaner 查看原因。", stays_title: "Kleaner 仍在后台运行", stays: "你的清理任务会继续运行。要全部停止：右键单击屏幕右下角的 Kleaner 图标，然后选择“退出”。", safe_body_tasks: "除了你的任务，还有 {size} 可以安全清理。打开 Kleaner 自行选择。", open: "打开 Kleaner", quit: "退出", title: "磁盘快满了", body: "{drive} 只剩 {free} 可用空间。打开 Kleaner 看看哪些可以清理。", safe_title: "可释放空间", safe_body: "{size} 可以安全清理（缓存、临时文件）。打开 Kleaner 自行选择：未经你同意不会删除任何内容。" },
        _ => Texts { next: "Next task: {name}, {when}", paused: "Tasks are paused", pause: "Pause all", resume: "Resume tasks", quit_tasks: "Quit (tasks stop)", task: "Task “{name}”", freed: "{size} freed.", nothing: "Nothing to delete this time.", failed: "The cleanup failed. Open the Log in Kleaner to see why.", off: "Turned off after 3 failures in a row. Open Kleaner to see why.", stays_title: "Kleaner keeps running in the background", stays: "Your cleanup tasks keep running. To stop everything: right-click the Kleaner icon at the bottom right of the screen, then Quit.", safe_body_tasks: "{size} more can go safely, on top of your tasks. Open Kleaner to choose.", open: "Open Kleaner", quit: "Quit", title: "Drive almost full", body: "{drive} has only {free} free. Open Kleaner to see what can go.", safe_title: "Space to free", safe_body: "{size} can go safely (caches, temporary files). Open Kleaner to choose: nothing is deleted without you." },
    }
}

/// Disque « presque plein » : moins de 10 % libre.
pub fn almost_full(free: u64, total: u64) -> bool {
    total > 0 && free.saturating_mul(10) < total
}

/// Une tâche libère parfois quelques Mo : « 0.0 GB » ne dirait rien.
fn gib(bytes: u64) -> String {
    if bytes < 1_000_000_000 { format!("{:.0} MB", (bytes as f64 / 1e6).max(1.0)) } else { format!("{:.1} GB", bytes as f64 / 1e9) }
}

/// Ce que les nettoyages sûrs sans admin libéreraient maintenant (estimation, rien n'est supprimé).
/// Même règle que le « sans risque » de l'Accueil (`useRecoverable`) : catalogue communautaire exclu.
fn safe_bytes() -> u64 {
    catalog::all()
        .iter()
        .filter(|c| c.level == Level::Safe && !c.admin && !c.ask && c.group != "community")
        .map(|c| catalog::estimate(c).bytes)
        .sum()
}

/// Le fichier `reminder` du dossier de données date le dernier rappel mensuel (absent : jamais).
fn monthly_due(file: &Path) -> bool {
    std::fs::metadata(file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|e| e >= MONTHLY)
}

/// Rappel mensuel coupé dans les Paramètres : fichier `no-reminder` du dossier de données (absent : actif).
pub fn reminder_enabled() -> bool {
    !crate::journal::data_dir().join("no-reminder").exists()
}

pub fn set_reminder(on: bool) -> std::io::Result<()> {
    let dir = crate::journal::data_dir();
    let file = dir.join("no-reminder");
    if on {
        std::fs::remove_file(&file).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
    } else {
        std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, b""))
    }
}

/// Effet Mica appliqué à la fenêtre (Windows 11) : l'interface rend alors la barre latérale translucide.
pub static MICA: AtomicBool = AtomicBool::new(false);
/// Démarré avec Windows : l'icône reste même sans tâche.
static MINIMIZED: AtomicBool = AtomicBool::new(false);
const ICON: &str = "kleaner";

/// Montre la fenêtre, en la créant si elle n'existe pas (ou plus).
pub fn show(app: &AppHandle) {
    // Deux demandes en même temps (double clic) ne doivent pas créer deux fenêtres.
    static OPENING: Mutex<()> = Mutex::new(());
    // Hors du fil de l'interface : y créer une fenêtre pendant un événement le bloquerait.
    let app = app.clone();
    std::thread::spawn(move || {
        let _one = OPENING.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.show();
            let _ = w.unminimize();
            let _ = w.set_focus();
        } else if let Err(e) = open(&app) {
            eprintln!("window: {e}");
        }
    });
}

pub fn open(app: &AppHandle) -> tauri::Result<()> {
    let w = tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?.build()?;
    // Windows 11 : Mica derrière la fenêtre (transparente) ; le CSS peint le fond partout ailleurs, donc Windows 10 ne change pas.
    if system::windows_build() >= 22000 {
        use tauri::window::{Effect, EffectsBuilder};
        MICA.store(w.set_effects(EffectsBuilder::new().effect(Effect::Mica).build()).is_ok(), Relaxed);
    }
    Ok(())
}

/// Dernière fenêtre fermée : Kleaner continue-t-il près de l'horloge ? Expliqué une fois, quand c'est à cause des tâches.
pub fn stays(app: &AppHandle) -> bool {
    let tasks = tasks::any_enabled();
    if !MINIMIZED.load(Relaxed) && !tasks {
        return false;
    }
    let dir = crate::journal::data_dir();
    let told = dir.join("tray-explained");
    if tasks && !told.exists() {
        let _ = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&told, b""));
        let tx = texts();
        let _ = app.notification().builder().title(tx.stays_title).body(tx.stays).show();
    }
    true
}

/// Une tâche vient de se couper toute seule : sans fenêtre ni icône, Kleaner tournerait sans qu'on puisse le voir ni le fermer.
pub fn quit_if_invisible(app: &AppHandle) {
    let invisible = || !MINIMIZED.load(Relaxed) && !tasks::any_enabled() && app.webview_windows().is_empty();
    if invisible() {
        // Le temps que la notification parte, et que l'utilisateur l'ouvre.
        std::thread::sleep(Duration::from_secs(10));
        if invisible() {
            app.exit(0);
        }
    }
}

/// Démarrage : `minimized` = lancé avec Windows, sans fenêtre.
pub fn start(app: &AppHandle, minimized: bool) -> tauri::Result<()> {
    MINIMIZED.store(minimized, Relaxed);
    refresh(app);
    if minimized { Ok(()) } else { open(app) }
}

/// « dimanche 20:00 », dans la langue et le format de Windows.
fn when(ts: u64) -> String {
    use windows_sys::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS};
    let st = tasks::local_time(ts);
    let (day, mut buf) = ("dddd".encode_utf16().chain([0]).collect::<Vec<u16>>(), [0u16; 80]);
    let text = |n: i32, b: &[u16]| String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize]);
    unsafe {
        let n = GetDateFormatEx(std::ptr::null(), 0, &st, day.as_ptr(), buf.as_mut_ptr(), buf.len() as i32, std::ptr::null());
        let date = text(n, &buf);
        let n = GetTimeFormatEx(std::ptr::null(), TIME_NOSECONDS, &st, std::ptr::null(), buf.as_mut_ptr(), buf.len() as i32);
        format!("{date} {}", text(n, &buf))
    }
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let tx = texts();
    let menu = Menu::with_items(app, &[&MenuItem::with_id(app, "open", tx.open, true, None::<&str>)?])?;
    let tasks = tasks::any_enabled();
    if tasks {
        let paused = tasks::paused();
        menu.append(&PredefinedMenuItem::separator(app)?)?;
        // « & » souligne la lettre suivante dans un menu Windows : doublé pour s'afficher.
        let state = if paused { Some(tx.paused.to_string()) } else { tasks::next().map(|(name, t)| tx.next.replace("{when}", &when(t)).replace("{name}", &name.replace('&', "&&"))) };
        if let Some(state) = state {
            menu.append(&MenuItem::with_id(app, "state", state, false, None::<&str>)?)?;
        }
        menu.append(&MenuItem::with_id(app, "pause", if paused { tx.resume } else { tx.pause }, true, None::<&str>)?)?;
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    menu.append(&MenuItem::with_id(app, "quit", if tasks { tx.quit_tasks } else { tx.quit }, true, None::<&str>)?)?;
    Ok(menu)
}

/// Icône à jour : créée, retirée ou menu refait selon les tâches.
pub fn refresh(app: &AppHandle) {
    let result = match (app.tray_by_id(ICON), MINIMIZED.load(Relaxed) || tasks::any_enabled()) {
        (Some(_), false) => {
            app.remove_tray_by_id(ICON);
            Ok(())
        }
        (Some(tray), true) => menu(app).and_then(|m| tray.set_menu(Some(m))),
        (None, true) => create(app),
        (None, false) => Ok(()),
    };
    if let Err(e) = result {
        eprintln!("tray: {e}");
    }
}

fn create(app: &AppHandle) -> tauri::Result<()> {
    let mut tray = TrayIconBuilder::with_id(ICON)
        .tooltip("Kleaner")
        .menu(&menu(app)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => show(app),
            "quit" => app.exit(0),
            "pause" => {
                let _ = tasks::pause(app, !tasks::paused());
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    static WATCH: Once = Once::new();
    WATCH.call_once(|| watch(app.clone()));
    Ok(())
}

/// Ce qu'une notification de tâche annonce.
pub enum TaskNews {
    Freed(u64),
    Nothing,
    Failed,
    Off,
}

pub fn notify_task(app: &AppHandle, name: &str, news: TaskNews) {
    let tx = texts();
    let body = match news {
        TaskNews::Freed(bytes) => tx.freed.replace("{size}", &gib(bytes)),
        TaskNews::Nothing => tx.nothing.into(),
        TaskNews::Failed => tx.failed.into(),
        TaskNews::Off => tx.off.into(),
    };
    let _ = app.notification().builder().title(tx.task.replace("{name}", name)).body(body).show();
}

/// Rappels, tant que Kleaner est près de l'horloge.
fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let tx = texts();
        let mut last: HashMap<String, Instant> = HashMap::new();
        loop {
            // Plus d'icône (dernière tâche coupée) : plus de rappel.
            if app.tray_by_id(ICON).is_some() {
                for d in scan::drives().into_iter().filter(|d| d.kind == DriveKind::Fixed && almost_full(d.free, d.total)) {
                    if last.get(&d.root).is_some_and(|t| t.elapsed() < REMIND_AGAIN) {
                        continue;
                    }
                    last.insert(d.root.clone(), Instant::now());
                    let body = tx.body.replace("{drive}", d.root.trim_end_matches('\\')).replace("{free}", &gib(d.free));
                    let _ = app.notification().builder().title(tx.title).body(body).show();
                }
            }
            std::thread::sleep(CHECK_EVERY);
            // Après la première attente : pas de rappel dès l'ouverture de session.
            let dir = crate::journal::data_dir();
            let file = dir.join("reminder");
            if app.tray_by_id(ICON).is_some() && reminder_enabled() && monthly_due(&file) {
                let bytes = safe_bytes();
                // Daté même sous le seuil : on ne réestime pas toutes les 30 min.
                let _ = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, b""));
                if bytes >= WORTH_IT {
                    let body = if tasks::any_enabled() { tx.safe_body_tasks } else { tx.safe_body }.replace("{size}", &gib(bytes));
                    let _ = app.notification().builder().title(tx.safe_title).body(body).show();
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{almost_full, gib, monthly_due, texts_for, when};

    #[test]
    fn every_language_keeps_its_placeholders() {
        // fr-FR, es-ES, de-DE, it-IT, pt-BR, ru-RU, zh-CN, en-US.
        let all = [0x040c, 0x0c0a, 0x0407, 0x0410, 0x0416, 0x0419, 0x0804, 0x0409].map(texts_for);
        for t in &all {
            assert!(t.next.contains("{name}") && t.next.contains("{when}"), "{}", t.next);
            assert!(t.body.contains("{drive}") && t.body.contains("{free}"), "{}", t.body);
            for s in [t.safe_body, t.safe_body_tasks, t.freed] {
                assert!(s.contains("{size}"), "{s}");
            }
            assert!(t.task.contains("{name}"), "{}", t.task);
            for s in [t.open, t.quit, t.title, t.safe_title, t.paused, t.pause, t.resume, t.quit_tasks, t.nothing, t.failed, t.off, t.stays_title, t.stays] {
                assert!(!s.is_empty() && !s.contains('{'), "{s}");
            }
        }
        let quit: std::collections::HashSet<_> = all.iter().map(|t| t.quit_tasks).collect();
        assert_eq!(quit.len(), 8, "chaque langue a ses propres textes");
        assert_eq!(texts_for(0x0411).open, "Open Kleaner", "japonais : anglais");
    }

    #[test]
    fn sizes_and_hours_are_readable() {
        assert_eq!([gib(0), gib(12_400_000), gib(2_340_000_000)], ["1 MB", "12 MB", "2.3 GB"]);
        // Le jour en toutes lettres et l'heure, dans la langue de Windows.
        let w = when(1_780_000_000);
        assert!(w.contains(' ') && w.chars().any(char::is_alphabetic) && w.chars().any(|c| c.is_ascii_digit()), "{w}");
    }

    #[test]
    fn under_ten_percent_is_almost_full() {
        assert!(almost_full(9, 100));
        assert!(!almost_full(10, 100));
        assert!(!almost_full(0, 0), "disque vide ou illisible");
    }

    #[test]
    fn monthly_reminder_waits_a_month() {
        let file = std::env::temp_dir().join(format!("kleaner-reminder-{}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        assert!(monthly_due(&file), "jamais rappelé");
        std::fs::write(&file, b"").unwrap();
        assert!(!monthly_due(&file), "rappelé à l'instant");
        std::fs::remove_file(&file).unwrap();
    }
}
