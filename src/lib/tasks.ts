import { useEffect, useState } from "react";
import type { Key, Lang } from "../i18n/useT";
import { listTasks, onTasksChanged, type Task, type TaskLast, type TasksView, type TaskWhen } from "./api";
import { formatBytes } from "./format";

export const DAYS = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"] as const;

/** Mêmes valeurs que `Options::default()` côté Rust (`tasks.rs`). */
export const DEFAULT_OPTIONS: Task["options"] = {
  minAgeDays: 7,
  recycleBinMinAgeDays: 30,
  minFreeMb: 100,
  skipOnBattery: true,
  skipDuringGame: true,
  notify: "if-freed",
};

export function newTask(name: string, clean: string[] = []): Task {
  return { name, clean, when: { type: "weekly", day: "sunday", time: "20:00", catchUp: true }, options: DEFAULT_OPTIONS };
}

export type Template = "light" | "browsers" | "developer" | "gamer";
export const TEMPLATES: Template[] = ["light", "browsers", "developer", "gamer"];

/** Tâche prête à vérifier. `cleaners` : ceux qu'une tâche a le droit de lancer. */
export function fromTemplate(id: Template, name: string, cleaners: { id: string; close: string[] }[]): Task {
  const pick = (test: (id: string) => boolean) => cleaners.filter((c) => test(c.id));
  const monthly: TaskWhen = { type: "every", every: 30, unit: "days" };
  switch (id) {
    case "light":
      return newTask(name, pick((c) => ["user-temp", "inet-cache", "crash-dumps"].includes(c)).map((c) => c.id));
    case "browsers": {
      const list = pick((c) => c.startsWith("browser-"));
      return {
        name,
        clean: list.map((c) => c.id),
        when: { type: "close", apps: [...new Set(list.flatMap((c) => c.close))] },
        // Le cache d'un navigateur est surtout récent : un âge minimum n'en laisserait presque rien partir.
        options: { ...DEFAULT_OPTIONS, minAgeDays: 0 },
      };
    }
    case "developer":
      return { ...newTask(name, pick((c) => c.startsWith("dev-")).map((c) => c.id)), when: monthly };
    case "gamer":
      return { ...newTask(name, pick((c) => c === "shader-cache" || c.startsWith("game-")).map((c) => c.id)), when: monthly };
  }
}

/** Nom lisible d'un processus : « chrome.exe » → « Google Chrome ». */
const APP_NAMES: Record<string, string> = {
  "chrome.exe": "Google Chrome",
  "msedge.exe": "Microsoft Edge",
  "code.exe": "VS Code",
  "ms-teams.exe": "Microsoft Teams",
  "afterfx.exe": "After Effects",
  "epicgameslauncher.exe": "Epic Games Launcher",
};
export function appName(exe: string): string {
  const base = exe.replace(/\.exe$/i, "");
  return APP_NAMES[exe.toLowerCase()] ?? base.charAt(0).toUpperCase() + base.slice(1);
}

type T = (key: Key) => string;

function dayName(day: (typeof DAYS)[number], lang: Lang): string {
  // Le 5 janvier 2026 est un lundi.
  return new Date(2026, 0, 5 + DAYS.indexOf(day)).toLocaleDateString(lang, { weekday: "long" });
}
export const dayNames = (lang: Lang) => DAYS.map((d) => [d, dayName(d, lang)] as const);

/** « dimanche à 20:00 », « tous les 30 jours », « quand Google Chrome se ferme ». */
export function whenText(w: TaskWhen, t: T, lang: Lang): string {
  switch (w.type) {
    case "startup":
      return t("task.when.startup").replace("{n}", String(w.delayMinutes));
    case "every":
      return t(w.unit === "hours" ? (w.every === 1 ? "task.when.hour" : "task.when.hours") : w.every === 1 ? "task.when.day" : "task.when.days").replace("{n}", String(w.every));
    case "weekly":
      return t("task.when.weekly").replace("{day}", dayName(w.day, lang)).replace("{time}", w.time);
    case "close": {
      const names = w.apps.map(appName);
      const short = names.length > 3 ? `${names.slice(0, 2).join(", ")} +${names.length - 2}` : names.join(", ");
      return t("task.when.close").replace("{app}", short);
    }
  }
}

/** « dans 3 jours », « dans 20 minutes ». */
export function inTime(ts: number, lang: Lang, now = Date.now() / 1000): string {
  const s = Math.max(0, ts - now);
  const f = new Intl.RelativeTimeFormat(lang, { numeric: "auto" });
  if (s < 3600) return f.format(Math.max(1, Math.round(s / 60)), "minute");
  return s < 2 * 86_400 ? f.format(Math.round(s / 3600), "hour") : f.format(Math.round(s / 86_400), "day");
}

/** Pourquoi un passage a été sauté, à partir du code écrit par Rust (`close:chrome.exe`, `battery`…). */
export function skipText(detail: string | null, t: T): string {
  if (detail?.startsWith("close:")) {
    const apps = detail.slice("close:".length).split(", ").map(appName).join(", ");
    return t("task.skip.close").replace("{app}", apps);
  }
  const known: Record<string, Key> = { battery: "task.skip.battery", game: "task.skip.game", admin: "task.skip.admin", min: "task.skip.min" };
  return detail && known[detail] ? t(known[detail]) : (detail ?? "");
}

export function lastText(last: TaskLast | null, t: T, lang: Lang): string {
  if (!last) return t("task.never");
  const date = new Date(last.ts * 1000).toLocaleString(lang, { dateStyle: "medium", timeStyle: "short" });
  const what =
    last.result === "skipped"
      ? skipText(last.detail, t)
      : last.result === "error"
        ? t("task.failed")
        : last.bytes > 0
          ? t("task.freed").replace("{size}", formatBytes(last.bytes, lang))
          : t("task.nothing");
  return `${t("task.last")} ${date} · ${what}`;
}

/** Les tâches, relues dès que Rust en change une (passage terminé, pause depuis l'icône). `null` : pas encore lues. */
export function useTasks(): TasksView | null {
  const [view, setView] = useState<TasksView | null>(null);
  useEffect(() => {
    const load = () => listTasks().then(setView, () => {});
    load();
    const off = onTasksChanged(load);
    // « dans 20 minutes » reste juste.
    const timer = setInterval(load, 60_000);
    return () => {
      clearInterval(timer);
      off.then((f) => f()).catch(() => {});
    };
  }, []);
  return view;
}

/** Tâche en cours d'écriture dans l'assistant. `id` : tâche existante qu'on modifie. `turnOn` : tâche jamais lancée qu'on active. */
export type Draft = { id?: number; enabled?: boolean; task: Task; step?: number; turnOn?: boolean };

/** « Léger » → « Léger (2) », premier numéro libre. */
export function copyName(name: string, taken: string[]): string {
  const base = name.slice(0, 70);
  let n = 2;
  while (taken.includes(`${base} (${n})`)) n++;
  return `${base} (${n})`;
}
