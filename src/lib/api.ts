// Seul point de contact entre l'interface et le Rust.
import { invoke } from "@tauri-apps/api/core";
import { friendlyError } from "./errors";
import { listen } from "@tauri-apps/api/event";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { withBusy, type ActionProgress } from "./busy";

/** `invoke` avec les erreurs connues traduites dans la langue de l'interface. */
function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(cmd, args).catch((e) => {
    throw friendlyError(String(e));
  });
}

/** Action qui modifie le disque : la fenêtre d'attente fige l'appli jusqu'à la fin. */
const busy = <T>(cmd: string, args?: Record<string, unknown>) => withBusy(() => call<T>(cmd, args));

export type JournalEntry = {
  ts: number;
  action: string;
  paths: string[];
  files: number;
  bytes: number;
  skipped: number;
  error: string | null;
  output: string | null;
  /** Nom de la tâche automatique qui a fait l'action. */
  task?: string;
};

export type JournalView = { path: string; entries: JournalEntry[] };

export type Category = "videos" | "images" | "audio" | "archives" | "installers" | "other";
export type Item = { size: number; path: string; modified: number };
export type ScanProgress = { files: number; bytes: number; denied: number };
export type ScanResult = {
  roots: string[];
  bytes: number;
  files: number;
  denied: number;
  cancelled: boolean;
  full_access: boolean;
  fast: boolean;
  duration_ms: number;
  top_files: Item[];
  top_dirs: Item[];
  videos: Item[];
  images: Item[];
  drives: { root: string; total: number; free: number }[];
  artifacts: Artifact[];
  tree: Item[];
  categories: { category: Category; bytes: number; files: number }[];
};
export type ActionReport = { files: number; bytes: number; failed?: string[] };

export const readJournal = (tasks = false, limit = 200) => call<JournalView>("read_journal", { limit, tasks });
export const removeKleanerData = () => call<void>("remove_kleaner_data");
export const revealInExplorer = (path: string) => revealItemInDir(path);

export const startScan = (roots?: string[]) => call<void>("start_scan", { roots });
export const cancelScan = () => call<void>("cancel_scan");
export const onScanProgress = (fn: (p: ScanProgress) => void) => listen<ScanProgress>("scan-progress", (e) => fn(e.payload));
export const onScanDone = (fn: (r: ScanResult) => void) => listen<ScanResult>("scan-done", (e) => fn(e.payload));

export const moveToTrash = (paths: string[]) => busy<ActionReport>("move_to_trash", { paths });
export const saveReport = (content: string) => call<string>("save_report", { content });
export const previewMedia = (path: string) => call<string>("preview_media", { path });
export const openMedia = (path: string) => call<void>("open_media", { path });

/** Texte du catalogue, des fiches ou du bilan : fr et en toujours, les autres langues quand elles sont traduites. */
export type Text = { fr: string; en: string } & Partial<Record<"es" | "de" | "it" | "pt" | "ru" | "zh", string>>;
export type Cleaner = {
  id: string;
  group: "windows" | "browsers" | "apps" | "dev" | "community" | "system" | "heavy";
  label: Text;
  what: Text;
  why: Text;
  effect: Text;
  paths: string[];
  only: string[];
  flat: boolean;
  admin: boolean;
  ask?: boolean;
  mode: "delete" | "command";
  level: "safe" | "heavy";
  close: string[];
  command: string | null;
};
export type CleanReport = {
  id: string;
  files: number;
  bytes: number;
  skipped: number;
  blocked_by: string[];
  output: string | null;
  error: string | null;
};
export type CleanersView = { elevated: boolean; cleaners: Cleaner[] };

export const listCleaners = () => call<CleanersView>("list_cleaners");
export const estimateCleaners = () => call<CleanReport[]>("estimate_cleaners");
/** `name` : nom affiché d'un nettoyage pendant la progression. Arrêter : ceux pas encore commencés ne sont pas lancés. */
export const runCleaners = (ids: string[], name?: (id: string) => string) =>
  withBusy(() => call<CleanReport[]>("run_cleaners", { ids }), { name, onStop: () => void call("cancel_action").catch(() => {}) });
export const onActionProgress = (fn: (p: ActionProgress) => void) =>
  listen<ActionProgress>("action-progress", (e) => fn(e.payload));
export type RestorePoint = { status: "created" } | { status: "recent"; ts: number } | { status: "failed"; detail: string };
export const createRestorePoint = () => busy<RestorePoint>("create_restore_point");
export const relaunchAdmin = () => call<void>("relaunch_admin");
export const isElevated = () => call<boolean>("is_elevated");
export const isInstalled = () => call<boolean>("is_installed");
export const isStore = () => call<boolean>("is_store");
export const installUpdate = (version: string) => call<void>("install_update", { version });
export const freedTotal = () => call<[number, number]>("freed_total");
export const micaEnabled = () => call<boolean>("mica");
export const autostartEnabled = () => call<boolean>("autostart_enabled");
export const setAutostart = (on: boolean) => call<void>("set_autostart", { on });
export const monthlyReminder = () => call<boolean>("monthly_reminder");
export const setMonthlyReminder = (on: boolean) => call<void>("set_monthly_reminder", { on });

export type Program = {
  id: string;
  name: string;
  publisher: string;
  version: string;
  bytes: number;
  install_date: string;
  location: string;
};
export const listPrograms = () => call<Program[]>("list_programs");
export const uninstallProgram = (id: string) => call<void>("uninstall_program", { id });
export const programSizes = () => call<{ id: string; bytes: number; last_used: number }[]>("program_sizes");

export type Verdict = "safe" | "cleanup" | "uninstall" | "breaks" | "personal" | "system" | "unknown";
export type Explanation = {
  path: string;
  verdict: Verdict;
  source: "rule" | "cleaner" | "program" | "unknown";
  rule: string | null;
  cleaner: string | null;
  what: Text;
  consequence: Text;
  howto: Text;
  /** Mettre cet élément seul à la Corbeille casserait le dossier qui le contient. */
  locked: boolean;
  /** Page officielle qui confirme la règle (affichée, jamais ouverte toute seule). */
  link?: string | null;
};
/** Supprimer à la main est dangereux : confirmation renforcée. */
export const isCritical = (v: Verdict) => v === "breaks" || v === "system" || v === "uninstall";
export const explainPaths = (paths: string[]) => call<Explanation[]>("explain_paths", { paths });

export type DriveInfo = { root: string; kind: "fixed" | "removable" | "network" | "cdrom" | "other"; total: number; free: number };
export const listDrives = () => call<DriveInfo[]>("list_drives");

export type Artifact = {
  path: string;
  kind: "node" | "python" | "rust" | "gradle" | "build" | "dart" | "next" | "dotnet";
  size: number;
  project: string;
  project_modified: number;
};
export const deleteArtifacts = (paths: string[]) => busy<CleanReport>("delete_artifacts", { paths });

export type DupGroup = { size: number; wasted: number; files: Item[] };
export const findDuplicates = () => call<DupGroup[]>("find_duplicates");
export const cancelDuplicates = () => call<void>("cancel_duplicates");
export const onDupProgress = (fn: (p: { done: number; total: number }) => void) =>
  listen<{ done: number; total: number }>("dup-progress", (e) => fn(e.payload));

export type PreviewView = {
  entries: { id: string; files: number; bytes: number; sample: Item[] }[];
  file: string;
};
export const previewCleaners = (ids: string[]) => call<PreviewView>("preview_cleaners", { ids });

export type Leftover = {
  path: string;
  name: string;
  place: "appdata" | "programs" | "profile" | "programfiles" | "programdata";
  size: number;
  modified: number;
  trashable: boolean;
  /** « android » : le SDK ou les émulateurs servent peut-être à d'autres outils (Flutter, Unity…). */
  warning: "android" | null;
};
export const findLeftovers = () => call<Leftover[]>("find_leftovers");
/** Restes d'un programme que Kleaner vient de désinstaller (il doit avoir disparu de la liste). */
export const findLeftoversFor = (id: string) => call<Leftover[]>("find_leftovers_for", { id });
export const trashLeftovers = (paths: string[]) => busy<ActionReport>("trash_leftovers", { paths });

export const restoreTrashed = (paths: string[]) => busy<ActionReport>("restore_trashed", { paths });

export type MovePlan = { source: string; files: number; bytes: number; targets: { root: string; dest: string; free: number }[] };
export const planMove = (path: string) => call<MovePlan>("plan_move", { path });
/** Renvoie le rapport et le dossier d'arrivée. */
export const moveFolder = (path: string, root: string) => call<[ActionReport, string]>("move_folder", { path, root });
export const cancelMove = () => call<void>("cancel_move");
export const moveBack = (original: string, moved: string) => busy<ActionReport>("move_back", { original, moved });
/** Déplacement que Kleaner n'a pas pu finir : l'original porte encore le nom « …kleaner-moving ». */
export type InterruptedMove = { action: "move" | "move-back"; original: string; parked: string; copy: string; ts: number };
export const interruptedMoves = () => call<InterruptedMove[]>("interrupted_moves");
/** « restored » : original remis à sa place ; « finished » : déplacement terminé. */
export const recoverMove = (parked: string) => busy<"restored" | "finished">("recover_move", { parked });
export const onMoveProgress = (fn: (p: { done: number; total: number }) => void) =>
  listen<{ done: number; total: number }>("move-progress", (e) => fn(e.payload));
export const bugReport = () => call<string>("bug_report");

export type CloudFile = { path: string; size: number; modified: number; pinned: boolean; provider: "OneDrive" | "Dropbox" };
export const onedriveRoots = () => call<string[]>("onedrive_roots");
export const onedriveFiles = () => call<CloudFile[]>("onedrive_files");
export const onedriveFree = (paths: string[]) => busy<ActionReport>("onedrive_free", { paths });

export type Gpu = { name: string; vendor: string; driver_version: string; driver_date: string };
export type Disk = { name: string; media: string; health: string; size: number };
export type SystemInfo = {
  os_name: string;
  os_release: string;
  os_build: number;
  manufacturer: string;
  model: string;
  memory: number;
  bios_version: string;
  bios_date: string;
  uptime: number;
  support_end: string | null;
  ltsc: boolean;
  gpus: Gpu[];
  disks: Disk[];
};
export type WinUpdateStatus = {
  updates: { title: string; kind: "Software" | "Driver"; size: number; mandatory: boolean }[];
  reboot_required: boolean;
  last_check: string;
};
export type AppUpdate = { name: string; id: string; version: string; available: string; self_update: boolean };
export const systemInfo = () => call<SystemInfo>("system_info");
export const windowsUpdates = () => call<WinUpdateStatus>("windows_updates");
export const openWindowsUpdate = () => call<void>("open_windows_update");
export const appUpdates = () => call<AppUpdate[]>("app_updates");
export const upgradeApps = (ids: string[]) => busy<[number, string]>("upgrade_apps", { ids });

export type StartupItem = {
  id: string;
  name: string;
  command: string;
  source: "registry" | "folder" | "task" | "service";
  machine: boolean;
  enabled: boolean;
  can_toggle: boolean;
  keep: boolean;
  slow_ms: number;
  missing: boolean;
};
export type Boot = { time: number; boot_ms: number };
export const listStartup = () => call<{ items: StartupItem[]; boots: Boot[] }>("list_startup");
export const setStartup = (id: string, enabled: boolean) => call<void>("set_startup", { id, enabled });

export type BrokenShortcut = { path: string; target: string; place: "desktop" | "startmenu" | "taskbar"; modified: number; machine: boolean };
export const findShortcuts = () => call<BrokenShortcut[]>("find_shortcuts");
export const trashShortcuts = (paths: string[]) => busy<ActionReport>("trash_shortcuts", { paths });

export type Advice = { kind: "installer" | "archive" | "game"; path: string; name: string; size: number; modified: number; app_id: number | null };
export const findAdvice = () => call<Advice[]>("find_advice");
export const trashAdvice = (paths: string[]) => busy<ActionReport>("trash_advice", { paths });
export const uninstallSteamGame = (appId: number) => call<void>("uninstall_steam_game", { appId });

export type PreinstalledApp = { id: string; name: string; package: string; family: string; size: number; warn: string | null };
export const findPreinstalled = () => call<PreinstalledApp[]>("find_preinstalled");
export const removePreinstalled = (ids: string[]) => busy<{ id: string; error: string | null }[]>("remove_preinstalled", { ids });
export const openStorePage = (family: string) => call<void>("open_store_page", { family });

export type HealthItem = {
  id: string;
  group: "system" | "disk" | "security";
  status: "ok" | "warn" | "bad" | "info" | "unknown";
  title: Text;
  detail: Text;
  fix: string | null;
};
export const healthReport = () => call<{ items: HealthItem[]; elevated: boolean }>("health_report");
export const healthDism = () => call<HealthItem>("health_dism");
export const openSystemPage = (uri: string) => call<void>("open_system_page", { uri });

export type Ghost = { id: string; name: string; version: string; publisher: string; command: string };
export const findGhosts = () => call<Ghost[]>("find_ghosts");
export const removeGhosts = (ids: string[]) => busy<number>("remove_ghosts", { ids });
export const restoreGhost = (file: string) => call<void>("restore_ghost", { file });

export type TaskWhen =
  | { type: "startup"; delayMinutes: number }
  | { type: "every"; every: number; unit: "hours" | "days" }
  | { type: "weekly"; day: "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "sunday"; time: string; catchUp: boolean }
  | { type: "close"; apps: string[] };
export type Task = {
  name: string;
  clean: string[];
  when: TaskWhen;
  options: {
    minAgeDays: number;
    recycleBinMinAgeDays: number;
    minFreeMb: number;
    skipOnBattery: boolean;
    skipDuringGame: boolean;
    notify: "always" | "if-freed" | "on-error" | "never";
  };
};
export type TaskLast = { ts: number; files: number; bytes: number; result: "ok" | "skipped" | "error"; detail: string | null };
export type Refused = { id: string; why: "unknown" | "heavy" | "ask" | "manual" | "admin" };
export type TaskView = { id: number; enabled: boolean; task: Task; nextRun: number | null; last: TaskLast | null; totalBytes: number; refused: Refused[] };
export type TasksView = { paused: boolean; tasks: TaskView[] };
export const listTasks = () => call<TasksView>("list_tasks");
export const onTasksChanged = (fn: () => void) => listen("tasks-changed", fn);
export const taskChoices = () => call<{ allowed: string[]; apps: string[] }>("task_choices");
export const saveTask = (id: number | undefined, task: Task, enabled: boolean) => call<number>("save_task", { id, task, enabled });
export const enableTask = (id: number, on: boolean) => call<void>("enable_task", { id, on });
export const deleteTask = (id: number) => call<void>("delete_task", { id });
export const pauseTasks = (on: boolean) => call<void>("pause_tasks", { on });
export const runTask = (id: number, name?: (id: string) => string) =>
  withBusy(() => call<TaskLast>("run_task", { id }), { name, onStop: () => void call("cancel_action").catch(() => {}) });
export const previewTask = (task: Task) => call<PreviewView>("preview_task", { task });
/** Chemin du fichier écrit, `null` si l'utilisateur annule. */
export const exportTasks = (ids: number[], name: string) => call<string | null>("export_tasks", { ids, name });
/** Fichier choisi dans la fenêtre de Windows : [nom, texte], `null` si l'utilisateur annule. */
export const pickTasks = () => call<[string, string] | null>("pick_tasks");
export type ImportItem = { name: string; task: Task | null; refused: Refused[]; error: string | null; taken: boolean };
export type ImportChoice = "add" | "replace" | "skip";
export const checkImport = (text: string) => call<ImportItem[]>("check_import", { text });
export const importTasks = (text: string, choices: ImportChoice[]) => call<number>("import_tasks", { text, choices });
export const autostartBroken = () => call<boolean>("autostart_broken");
