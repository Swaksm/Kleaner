// Tâches fictives du mode « demo ». `?tasks=0` : aucune ; `?paused` : tout en pause.
import type { ImportItem, Task, TasksView } from "../lib/api";
import { DEFAULT_OPTIONS } from "../lib/tasks";
import { cleaners } from "./data";
import { emit } from "./event";
import { preview } from "./extras";

const now = () => Math.floor(Date.now() / 1000);
const q = new URLSearchParams(location.search);
const options = DEFAULT_OPTIONS;
const allowed = () => cleaners().filter((c) => c.id === "recycle-bin" || (c.level === "safe" && c.mode === "delete" && !c.ask && !c.admin));

let view: TasksView = {
  paused: q.has("paused"),
  tasks:
    q.get("tasks") === "0"
      ? []
      : [
          {
            id: 1,
            enabled: true,
            task: { name: "Light", clean: ["user-temp", "recycle-bin"], when: { type: "weekly", day: "sunday", time: "20:00", catchUp: true }, options },
            nextRun: now() + 3 * 86_400,
            last: { ts: now() - 86_000, files: 8_212, bytes: 1_400_000_000, result: "ok", detail: null },
            totalBytes: 18_200_000_000,
            refused: [],
          },
          {
            id: 2,
            enabled: true,
            task: { name: "Chrome", clean: ["browser-chrome"], when: { type: "close", apps: ["chrome.exe"] }, options },
            nextRun: null,
            last: { ts: now() - 3_000, files: 0, bytes: 0, result: "skipped", detail: "close:chrome.exe" },
            totalBytes: 0,
            refused: [],
          },
          {
            id: 3,
            enabled: false,
            task: { name: "Developer", clean: ["dev-npm"], when: { type: "every", every: 30, unit: "days" }, options },
            nextRun: null,
            last: null,
            totalBytes: 0,
            refused: [],
          },
        ],
};

function change(next: TasksView["tasks"], paused = view.paused) {
  view = { paused, tasks: next };
  emit("tasks-changed", null);
}

const IMPORT: ImportItem[] = [
  { name: "Gamer", taken: false, error: null, refused: [], task: { name: "Gamer", clean: ["shader-cache"], when: { type: "every", every: 30, unit: "days" }, options } },
  { name: "Light", taken: true, error: null, refused: [{ id: "windows-old", why: "heavy" }, { id: "super-clean", why: "unknown" }], task: { name: "Light", clean: ["user-temp"], when: { type: "weekly", day: "monday", time: "09:00", catchUp: true }, options } },
];

export async function tasksCommand(cmd: string, a: Record<string, unknown>): Promise<unknown> {
  const id = a.id as number | undefined;
  switch (cmd) {
    case "list_tasks":
      return view;
    case "task_choices":
      return { allowed: allowed().map((c) => c.id), apps: [...new Set(allowed().flatMap((c) => c.close))].sort() };
    case "save_task": {
      const task = a.task as Task;
      const at = id ?? Math.max(0, ...view.tasks.map((x) => x.id)) + 1;
      const old = view.tasks.find((x) => x.id === at);
      const next = { id: at, enabled: a.enabled as boolean, task, nextRun: a.enabled && task.when.type !== "close" ? now() + 86_400 : null, last: old?.last ?? null, totalBytes: old?.totalBytes ?? 0, refused: [] };
      change(old ? view.tasks.map((x) => (x.id === at ? next : x)) : [...view.tasks, next]);
      return at;
    }
    case "enable_task":
      return change(view.tasks.map((x) => (x.id === id ? { ...x, enabled: a.on as boolean } : x)));
    case "delete_task":
      return change(view.tasks.filter((x) => x.id !== id));
    case "pause_tasks":
      return change(view.tasks, a.on as boolean);
    case "run_task": {
      const last = { ts: now(), files: 1_204, bytes: 640_000_000, result: "ok" as const, detail: null };
      change(view.tasks.map((x) => (x.id === id ? { ...x, last, totalBytes: x.totalBytes + last.bytes } : x)));
      return last;
    }
    case "preview_task":
      return preview((a.task as Task).clean);
    case "export_tasks":
      return `C:\\Users\\alex\\Documents\\${a.name}.kleaner.json`;
    case "pick_tasks":
      return ["gamer.kleaner.json", "{}"];
    case "check_import":
      return IMPORT;
    case "import_tasks":
      return (a.choices as string[]).filter((c) => c !== "skip").length;
  }
  throw new Error(`demo : ${cmd} n'est pas simulé`);
}
