// @vitest-environment jsdom
// Chaque page, dans chaque langue : pas de plantage, pas d'erreur dans la console, pas de texte manquant.
import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import App from "../App";
import { scanResult } from "../demo/data";
import { LANGS, setLang } from "../i18n/useT";
import { PAGES, sectionOf, TABS, type Section } from "../lib/nav";
import { setScanResult } from "../lib/scanStore";
import { answer, sent } from "../test/tauri";

const errors = vi.spyOn(console, "error");
beforeEach(() => {
  errors.mockClear();
  localStorage.setItem("disclaimerAccepted", "1");
  localStorage.setItem("setupDone", "1");
  localStorage.setItem("movedSeen", "1");
});
afterEach(() => {
  cleanup();
  setScanResult(null);
  setLang("en");
});

const settle = () => act(() => new Promise((r) => setTimeout(r, 20)));

/** Ouvre une page comme l'utilisateur : l'espace, puis l'onglet. */
async function open(page: string) {
  const s = sectionOf(page as never);
  const nav = document.querySelector<HTMLElement>(`[data-tour="nav-${s}"]`)!;
  act(() => nav.click());
  if (s in TABS && TABS[s as Section].length > 1) act(() => document.querySelector<HTMLElement>(`[data-tab="${page}"]`)!.click());
  await settle();
}

/** Texte de la page affichée. */
const visible = () => [...document.querySelectorAll<HTMLElement>("main .page")].filter((p) => !p.hidden).map((p) => p.textContent).join(" ");

function healthy(page: string) {
  const text = visible();
  expect(text.length, page).toBeGreaterThan(10);
  expect(text, page).not.toMatch(/undefined|\[object|NaN|Something went wrong|\{(n|name|size|date|app)\}/);
}

describe.each(LANGS.map(([l]) => l))("langue %s", (lang) => {
  test.each([false, true])("toutes les pages s'affichent (analyse faite : %s)", async (scanned) => {
    setLang(lang);
    if (scanned) setScanResult(scanResult());
    render(<App />);
    await settle();
    for (const page of PAGES) {
      await open(page);
      healthy(page);
    }
    expect(errors.mock.calls.map((c) => c[0])).toEqual([]);
  });
});

test("Rust en panne : chaque page montre l'erreur, aucune ne plante", async () => {
  const commands = ["list_drives", "list_cleaners", "estimate_cleaners", "find_leftovers", "list_startup", "health_report", "is_elevated", "autostart_enabled", "is_installed", "is_store", "monthly_reminder", "onedrive_roots", "onedrive_files", "find_shortcuts", "find_ghosts", "autostart_broken", "list_programs", "program_sizes", "system_info", "find_advice", "find_preinstalled", "freed_total", "interrupted_moves", "read_journal", "explain_paths", "list_tasks", "task_choices"];
  for (const c of commands)
    answer(c, () => {
      throw "disk on fire";
    });
  setScanResult(scanResult());
  render(<App />);
  await settle();
  for (const page of PAGES) {
    await open(page);
    expect(document.body.textContent, page).not.toContain("Something went wrong");
    if (["cleanup", "onedrive", "shortcuts", "advice", "startup", "health", "updates", "journal", "programs"].includes(page)) expect(visible(), page).toContain("disk on fire");
  }
});

test("ouvrir les pages ne modifie rien et ne cherche rien sur Internet", async () => {
  setScanResult(scanResult());
  render(<App />);
  for (const page of PAGES) await open(page);
  for (const cmd of ["run_cleaners", "move_to_trash", "delete_artifacts", "trash_leftovers", "trash_advice", "trash_shortcuts", "remove_ghosts", "remove_preinstalled", "onedrive_free", "uninstall_program", "set_startup", "set_autostart", "run_task", "save_task", "enable_task", "move_folder", "windows_updates", "app_updates", "upgrade_apps", "relaunch_admin", "remove_kleaner_data"])
    expect(sent(cmd), cmd).toEqual([]);
  expect(fetch).not.toHaveBeenCalled();
});
