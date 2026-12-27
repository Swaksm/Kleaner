import type { Key } from "../i18n/useT";

/** Les 5 espaces de la barre latérale, dans l'ordre de Ctrl+1…5, et leurs onglets. */
export const SECTIONS = ["home", "files", "cleanup", "auto", "pc"] as const;
export const TABS = {
  home: ["home"],
  files: ["analyse", "media", "onedrive"],
  cleanup: ["cleanup", "duplicates", "advice", "projects", "shortcuts"],
  auto: ["auto"],
  pc: ["programs", "startup", "health", "updates"],
} as const;
export type Section = (typeof SECTIONS)[number];
export type Page = (typeof TABS)[Section][number] | "journal" | "settings";

export const PAGES: Page[] = [...SECTIONS.flatMap((s) => [...TABS[s]]), "journal", "settings"];

export function sectionOf(page: Page): Section | "journal" | "settings" {
  return SECTIONS.find((s) => (TABS[s] as readonly string[]).includes(page)) ?? (page as "journal" | "settings");
}

/** Nom d'un onglet : le premier de Fichiers et de Nettoyage s'appelle « Vue d'ensemble ». */
export const tabKey = (page: Page): Key => (page === "analyse" || page === "cleanup" ? "tab.overview" : (`nav.${page}` as Key));

/** Dernier onglet ouvert d'un espace ; le premier sinon. */
export function lastTab(section: Section): Page {
  try {
    const saved = localStorage.getItem(`tab:${section}`);
    if ((TABS[section] as readonly string[]).includes(saved ?? "")) return saved as Page;
  } catch {}
  return TABS[section][0];
}

export function rememberTab(page: Page) {
  const s = sectionOf(page);
  try {
    if (s in TABS && TABS[s as Section].length > 1) localStorage.setItem(`tab:${s}`, page);
  } catch {}
}

/** Sans accents ni majuscules : « sante » trouve « Santé et sécurité ». */
const plain = (s: string) =>
  s
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();

/** Entrées de Ctrl+K qui contiennent tous les mots tapés. */
export function match<T extends { label: string }>(entries: T[], query: string): T[] {
  const words = plain(query).split(/\s+/).filter(Boolean);
  return entries.filter((e) => words.every((w) => plain(e.label).includes(w)));
}
