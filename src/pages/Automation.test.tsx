// @vitest-environment jsdom
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { emit } from "../demo/event";
import { setLang } from "../i18n/useT";
import type { Task, TasksView, TaskView } from "../lib/api";
import { DEFAULT_OPTIONS, newTask, type Draft } from "../lib/tasks";
import { answer, sent } from "../test/tauri";
import { box, button, click, dialog, findButton, noDialog, shows, T } from "../test/ui";
import { Automation } from "./Automation";

const weekly: Task = { name: "Light", clean: ["user-temp", "recycle-bin"], when: { type: "weekly", day: "sunday", time: "20:00", catchUp: true }, options: DEFAULT_OPTIONS };
const last = { ts: 1_795_000_000, files: 3, bytes: 1024 ** 2, result: "ok" as const, detail: null };
const task = (id: number, more: Partial<TaskView> = {}, t: Partial<Task> = {}): TaskView => ({ id, enabled: true, task: { ...weekly, ...t }, nextRun: null, last, totalBytes: 0, refused: [], ...more });

let view: TasksView;
const go = vi.fn();
function Page({ start, elevated = false }: { start: Draft | null; elevated?: boolean }) {
  const [draft, setDraft] = useState(start);
  return <Automation draft={draft} setDraft={setDraft} elevated={elevated} go={go} />;
}
const page = (start: Draft | null = null, elevated = false) => render(<Page start={start} elevated={elevated} />);
const row = (name: string) => screen.getByRole("switch", { name }).closest("li")!;
async function menu(name: string, action: string) {
  await screen.findByRole("switch", { name });
  click(`${T("task.more")} : ${name}`);
  fireEvent.click(screen.getByRole("menuitem", { name: action }));
}

beforeEach(() => {
  setLang("en");
  go.mockClear();
  view = { paused: false, tasks: [task(1)] };
  answer("list_tasks", () => view);
  for (const c of ["enable_task", "delete_task", "pause_tasks"]) answer(c, () => undefined);
  answer("save_task", () => 9);
});

describe("activer une tâche", () => {
  test("déjà lancée une fois : l'interrupteur agit tout de suite", async () => {
    view.tasks = [task(1, { enabled: false })];
    page();
    fireEvent.click(await screen.findByRole("switch", { name: "Light" }));
    await waitFor(() => expect(sent("enable_task")).toEqual([{ id: 1, on: true }]));
  });

  test("importée ou dupliquée (jamais lancée) : l'essai à blanc d'abord, sans ce qui est refusé", async () => {
    view.tasks = [task(4, { enabled: false, last: null, refused: [{ id: "windows-old", why: "heavy" }] }, { clean: ["user-temp", "windows-old"] })];
    page();
    fireEvent.click(await screen.findByRole("switch", { name: "Light" }));
    await shows(T("wizard.wouldDelete"));
    expect(sent("enable_task")).toEqual([]);
    expect(sent("save_task")).toEqual([]);
    await waitFor(() => expect((sent("preview_task")[0].task as Task).clean).toEqual(["user-temp"]));
    click(T("wizard.turnOn"));
    await waitFor(() => expect(sent("save_task")).toEqual([{ id: 4, enabled: true, task: { ...weekly, clean: ["user-temp"] } }]));
  });

  test("désactiver ne demande rien", async () => {
    view.tasks = [task(1, { last: null })];
    page();
    fireEvent.click(await screen.findByRole("switch", { name: "Light" }));
    await waitFor(() => expect(sent("enable_task")).toEqual([{ id: 1, on: false }]));
  });

  test("tout est refusé : essai impossible, l'erreur de Rust s'affiche", async () => {
    view.tasks = [task(1, { enabled: false, last: null, refused: [{ id: "windows-old", why: "heavy" }] }, { clean: ["windows-old"] })];
    answer("enable_task", () => {
      throw "Nothing in this task is allowed";
    });
    page();
    fireEvent.click(await screen.findByRole("switch", { name: "Light" }));
    await shows("Nothing in this task is allowed");
    expect(button(T("task.test"), row("Light")).disabled).toBe(true);
    await shows(T("task.why.heavy"));
  });
});

describe("menu d'une tâche", () => {
  test("lancer : résultat ok, sauté, en erreur", async () => {
    page();
    for (const [result, detail, text] of [["ok", null, "Light · "], ["skipped", "battery", "Light · "], ["error", "boom", "Light · "]] as const) {
      answer("run_task", () => ({ ...last, result, detail }));
      await menu("Light", T("task.runNow"));
      await shows(text);
    }
    answer("run_task", () => {
      throw "Task not found";
    });
    await menu("Light", T("task.runNow"));
    await shows("Task not found");
    expect(sent("run_task").length).toBe(4);
  });

  test("le menu se ferme avec Échap ou un clic ailleurs", async () => {
    page();
    await screen.findByRole("switch", { name: "Light" });
    const more = () => click(`${T("task.more")} : Light`);
    more();
    fireEvent.keyDown(document, { key: "a" });
    expect(screen.queryByRole("menu")).not.toBeNull();
    fireEvent.keyDown(document, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    more();
    fireEvent.mouseDown(screen.getByRole("menu"));
    expect(screen.queryByRole("menu")).not.toBeNull();
    fireEvent.mouseDown(document.body);
    expect(screen.queryByRole("menu")).toBeNull();
    more();
    more();
    expect(screen.queryByRole("menu")).toBeNull();
  });

  test("dupliquer : une copie désactivée, avec un autre nom", async () => {
    page();
    await menu("Light", T("task.duplicate"));
    await waitFor(() => expect(sent("save_task").length).toBe(1));
    const a = sent("save_task")[0] as { id?: number; enabled: boolean; task: Task };
    expect(a.id).toBeUndefined();
    expect(a.enabled).toBe(false);
    expect(a.task.name).not.toBe("Light");
  });

  test("supprimer demande confirmation", async () => {
    page();
    await menu("Light", T("task.delete"));
    click(T("common.cancel"), await dialog());
    await noDialog();
    expect(sent("delete_task")).toEqual([]);
    await menu("Light", T("task.delete"));
    click(T("task.delete"), await dialog());
    await waitFor(() => expect(sent("delete_task")).toEqual([{ id: 1 }]));
  });

  test("tester : un aperçu, rien n'est lancé", async () => {
    page();
    await screen.findByRole("switch", { name: "Light" });
    click(T("task.test"));
    const d = await dialog();
    await waitFor(() => expect(sent("preview_task").length).toBe(1));
    click(T("report.close"), d);
    await noDialog();
    expect(sent("run_task")).toEqual([]);
  });

  test("modifier : le bouton dit Enregistrer et garde l'état", async () => {
    view.tasks = [task(1, { enabled: false })];
    page();
    await menu("Light", T("task.edit"));
    await shows(T("task.editing"));
    click(T("wizard.next"));
    click(T("wizard.back"));
    click(T("wizard.next"));
    click(T("wizard.next"));
    const name = within(document.querySelector(".card")!).getAllByRole("textbox")[0];
    fireEvent.change(name, { target: { value: " " } });
    expect(button(T("wizard.save")).disabled).toBe(true);
    fireEvent.change(name, { target: { value: "Mine" } });
    click(T("wizard.save"));
    await waitFor(() => expect(sent("save_task")).toEqual([{ id: 1, enabled: false, task: { ...weekly, name: "Mine" } }]));
    await shows(T("task.saved"));
  });
});

test("pause et reprise de tout ; la liste se relit quand Rust le dit", async () => {
  page();
  await screen.findByRole("switch", { name: "Light" });
  click(T("auto.pause"));
  await waitFor(() => expect(sent("pause_tasks")).toEqual([{ on: true }]));
  view = { ...view, paused: true };
  act(() => emit("tasks-changed", null));
  await shows(T("auto.allPaused"));
  click(T("auto.resume"));
  await waitFor(() => expect(sent("pause_tasks").length).toBe(2));
  click(T("nav.settings"));
  expect(go).toHaveBeenCalledWith("settings");
});

describe("assistant", () => {
  const start = (t: Partial<Task> = {}): Draft => ({ task: { ...newTask(""), ...t } });
  const when = (key: string) => fireEvent.click(screen.getByRole("radio", { name: T(`when.${key}` as never) }));
  const next = () => click(T("wizard.next"));

  test("rien de coché : on ne peut pas continuer ; ce qui est interdit ne passe pas", async () => {
    page(start({ clean: ["windows-old", "not-a-cleaner"] }));
    await findButton(T("wizard.next"));
    await waitFor(() => expect(button(T("wizard.next")).disabled).toBe(true));
    const search = screen.getByRole("searchbox");
    fireEvent.change(search, { target: { value: "zzz" } });
    await shows(T("filter.none"));
    fireEvent.change(search, { target: { value: "" } });
    fireEvent.click(box(T("cleanup.showEmpty")));
    const all = screen.getAllByRole("checkbox");
    fireEvent.click(all[0]);
    expect(button(T("wizard.next")).disabled).toBe(false);
    fireEvent.click(all[0]);
    expect(button(T("wizard.next")).disabled).toBe(true);
    click(T("common.cancel"));
    await shows(T("auto.mine"));
  });

  test("les quatre déclencheurs et toutes les options arrivent dans la tâche", async () => {
    answer("autostart_enabled", () => true);
    page(start({ clean: ["user-temp", "recycle-bin"] }));
    await findButton(T("wizard.next"));
    next();
    const number = (k: string, v: string) => fireEvent.change(screen.getByRole("spinbutton", { name: T(k as never) }), { target: { value: v } });
    when("startup");
    number("when.delay", "12");
    when("close");
    expect(button(T("wizard.next")).disabled).toBe(true);
    const add = () => screen.getByRole("combobox", { name: T("when.addApp") }) as HTMLSelectElement;
    fireEvent.change(add(), { target: { value: add().options[1].value } });
    expect(button(T("wizard.next")).disabled).toBe(false);
    click(new RegExp(`^${T("when.removeApp")}`));
    expect(button(T("wizard.next")).disabled).toBe(true);
    when("weekly");
    fireEvent.change(screen.getByRole("combobox", { name: T("when.day") }), { target: { value: "friday" } });
    fireEvent.change(screen.getByLabelText(T("when.time")), { target: { value: "" } });
    expect(button(T("wizard.next")).disabled).toBe(true);
    fireEvent.change(screen.getByLabelText(T("when.time")), { target: { value: "07:30" } });
    fireEvent.click(box(T("when.catchUp")));
    when("every");
    // Hors limites : la valeur ne change pas.
    number("when.number", "0");
    number("when.number", "3");
    fireEvent.change(screen.getByRole("combobox", { name: T("when.unit") }), { target: { value: "hours" } });
    number("opt.minAge", "2");
    number("opt.bin", "0");
    await shows(T("wizard.binAll"));
    number("opt.minFree", "500");
    const field = screen.getByRole("spinbutton", { name: T("opt.minFree") }) as HTMLInputElement;
    fireEvent.change(field, { target: { value: "-4" } });
    fireEvent.blur(field);
    expect(field.value).toBe("500");
    fireEvent.click(box(T("opt.battery")));
    fireEvent.click(box(T("opt.game")));
    fireEvent.change(screen.getByRole("combobox", { name: new RegExp(T("opt.notify")) }), { target: { value: "never" } });
    next();
    await waitFor(() => expect(sent("preview_task").length).toBe(1));
    await waitFor(() => expect(button(T("preview.button")).disabled).toBe(false));
    click(T("preview.button"));
    click(T("report.close"), await dialog());
    click(T("wizard.turnOn"));
    await waitFor(() => expect(sent("save_task").length).toBe(1));
    const a = sent("save_task")[0] as { task: Task; enabled: boolean };
    expect(a.enabled).toBe(true);
    expect(a.task.when).toEqual({ type: "every", every: 3, unit: "hours" });
    expect(a.task.options).toEqual({ minAgeDays: 2, recycleBinMinAgeDays: 0, minFreeMb: 500, skipOnBattery: !DEFAULT_OPTIONS.skipOnBattery, skipDuringGame: !DEFAULT_OPTIONS.skipDuringGame, notify: "never" });
    expect(a.task.name.length).toBeGreaterThan(0);
  });

  test("première tâche : « Démarrer avec Windows » proposé ; un refus des droits admin ne perd pas la tâche", async () => {
    view.tasks = [];
    answer("relaunch_admin", () => {
      throw "This needs administrator rights";
    });
    page({ ...start({ clean: ["user-temp"], name: "Mine" }), step: 3 });
    await waitFor(() => expect(box(T("wizard.autostart")).checked).toBe(true));
    click(T("wizard.turnOn"));
    await waitFor(() => expect(sent("save_task").length).toBe(1));
    await shows(T("error.admin"));
    expect(sent("relaunch_admin").length).toBe(1);
  });

  test("case décochée : rien n'est changé au démarrage de Windows", async () => {
    view.tasks = [];
    page({ ...start({ clean: ["user-temp"], name: "Mine" }), step: 3 }, true);
    await waitFor(() => expect(box(T("wizard.autostart")).checked).toBe(true));
    fireEvent.click(box(T("wizard.autostart")));
    click(T("wizard.turnOn"));
    await shows(T("task.saved"));
    expect(sent("set_autostart")).toEqual([]);
  });

  test("enregistrement refusé : l'erreur s'affiche et le brouillon reste ; essai en erreur aussi", async () => {
    answer("save_task", () => {
      throw "Not allowed in a task: windows-old";
    });
    answer("preview_task", () => {
      throw "preview failed";
    });
    page({ ...start({ clean: ["user-temp"], name: "Mine" }), step: 3 });
    await shows("preview failed");
    click(T("wizard.turnOn"));
    await shows("Not allowed in a task");
    expect(button(T("wizard.turnOn")).disabled).toBe(false);
  });
});

test("modèles : ouvrent l'essai à blanc, jamais activés d'un clic", async () => {
  page();
  fireEvent.click((await screen.findAllByRole("button", { name: T("template.use") }))[0]);
  await shows(T("wizard.wouldDelete"));
  expect(sent("save_task")).toEqual([]);
});

describe("fichiers de tâches", () => {
  const file = (text: string, name = "a.kleaner.json") => new File([text], name);
  /** La fenêtre « Ouvrir » de Windows rend ce fichier. */
  const pick = (text: string) => {
    answer("pick_tasks", () => ["a.kleaner.json", text]);
    click(T("auto.import"));
  };

  test("exporter : choix des tâches, annulation, erreur, chemin écrit", async () => {
    view.tasks = [task(1), task(2, {}, { name: "Other" })];
    page();
    fireEvent.click(await findButton(T("auto.export")));
    let d = await dialog();
    fireEvent.click(box("Light", d));
    fireEvent.click(box("Other", d));
    expect(button(T("export.save"), d).disabled).toBe(true);
    fireEvent.click(box("Other", d));
    answer("export_tasks", () => null); // « Enregistrer sous » annulé
    click(T("export.save"), d);
    await waitFor(() => expect(sent("export_tasks")).toEqual([{ ids: [2], name: "Other" }]));
    answer("export_tasks", () => {
      throw "disk full";
    });
    click(T("export.save"), d);
    await shows("disk full");
    answer("export_tasks", () => "C:\\x.kleaner.json");
    fireEvent.click(box("Light", d));
    click(T("export.save"), d);
    await shows("C:\\x.kleaner.json");
    expect(sent("export_tasks")[2].name).toBe("my-tasks");
    await menu("Other", T("auto.export"));
    d = await dialog();
    expect(box("Other", d).checked).toBe(true);
    expect(box("Light", d).checked).toBe(false);
    click(T("common.cancel"), d);
    await noDialog();
  });

  test("importer : aperçu d'abord, chaque choix respecté, refusés expliqués", async () => {
    page();
    await findButton(T("auto.import"));
    pick("{}");
    const d = await dialog();
    await waitFor(() => expect(d.textContent).toContain("Gamer"));
    expect(d.textContent).toContain(T("task.why.heavy"));
    expect(sent("import_tasks")).toEqual([]);
    fireEvent.change(within(d).getByRole("combobox"), { target: { value: "skip" } });
    click(T("import.run").replace("{n}", "1"), d);
    await waitFor(() => expect(sent("import_tasks")).toEqual([{ text: "{}", choices: ["add", "skip"] }]));
    await shows(T("import.done").replace("{n}", "1"));
  });

  test("fichier illisible ou import refusé : message, rien d'ajouté", async () => {
    answer("check_import", () => {
      throw "Not a Kleaner tasks file (bad JSON)";
    });
    const { unmount } = page();
    await findButton(T("auto.import"));
    pick("nope");
    await shows(T("error.notTasks"));
    unmount();
    answer("check_import", () => [
      { name: "A", taken: false, error: null, refused: [], task: weekly },
      { name: "B", taken: false, error: "bad time", refused: [], task: null },
    ]);
    answer("import_tasks", () => {
      throw "locked";
    });
    page();
    await findButton(T("auto.import"));
    pick("x");
    await shows("bad time");
    click(T("import.run").replace("{n}", "1"), await dialog());
    await shows("locked");
    click(T("common.cancel"), await dialog());
    await noDialog();
  });

  test("fenêtre « Ouvrir » annulée : rien ne change ; fichier illisible : message", async () => {
    answer("pick_tasks", () => null);
    page();
    await findButton(T("auto.import"));
    click(T("auto.import"));
    await waitFor(() => expect(sent("pick_tasks").length).toBe(1));
    await noDialog();
    answer("pick_tasks", () => {
      throw "Not a Kleaner tasks file (too big)";
    });
    click(T("auto.import"));
    await shows(T("error.notTasks"));
    expect(sent("check_import")).toEqual([]);
  });

  test("un gros fichier lâché par erreur n'est pas lu ; un fichier de tâches lâché s'ouvre", async () => {
    page();
    await findButton(T("auto.import"));
    const root = document.querySelector(".page")!;
    fireEvent.drop(root, { dataTransfer: { files: [file("x".repeat(1_000_001))] } });
    await shows(T("error.notTasks"));
    expect(sent("check_import")).toEqual([]);
    fireEvent.drop(root, { dataTransfer: { files: [] } });
    fireEvent.drop(root, { dataTransfer: { files: [file("{}")] } });
    await waitFor(() => expect(sent("check_import")).toEqual([{ text: "{}" }]));
  });
});
