// @vitest-environment jsdom
import { act, fireEvent, render, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { cleaners, estimates } from "../demo/data";
import { emit } from "../demo/event";
import { setLang } from "../i18n/useT";
import type { Cleaner } from "../lib/api";
import { BusyOverlay } from "../components/BusyOverlay";
import { answer, sent } from "../test/tauri";
import { box, button, click, dialog, findButton, hides, noDialog, shows, T } from "../test/ui";
import { Cleanup } from "./Cleanup";

const go = vi.fn();
const automate = vi.fn();
const quickDone = vi.fn();
const page = (quick = false) =>
  render(
    <>
      <Cleanup quick={quick} onQuickDone={quickDone} go={go} onAutomate={automate} />
      <BusyOverlay />
    </>,
  );
const community = (id: string): Cleaner => ({ ...cleaners().find((c) => c.id === "user-temp")!, id, group: "community", label: { en: `Community ${id}`, fr: id }, paths: ["C:\\x"], only: ["*.log"] });
const label = (id: string) => cleaners().find((c) => c.id === id)!.label.en;
const ran = () => sent("run_cleaners").map((a) => a.ids);

beforeEach(() => {
  setLang("en");
  go.mockClear();
  automate.mockClear();
  quickDone.mockClear();
  // Un nettoyage de chaque sorte : communautaire, à demander, bloqué, admin.
  answer("list_cleaners", () => ({ elevated: false, cleaners: [...cleaners(), community("one"), community("two")] }));
  answer("estimate_cleaners", () => [
    ...estimates().map((r) => (r.id === "browser-edge" ? { ...r, blocked_by: ["msedge.exe"] } : r.id === "dev-maven" ? { ...r, bytes: 5e9, files: 9 } : r)),
    { ...estimates()[0], id: "one", bytes: 7e8 },
    { ...estimates()[0], id: "two", bytes: 0, files: 0 },
  ]);
});

describe("sélection", () => {
  test("rien n'est coché d'office", async () => {
    page();
    await findButton(new RegExp(T("cleanup.selectSafe")));
    expect(document.querySelectorAll(".cleaner input:checked").length).toBe(0);
    expect(document.body.textContent).toContain(T("cleanup.nothing"));
  });

  test("« sans risque » : ni catalogue communautaire, ni ce qui demande un avis, ni bloqué, ni lourd", async () => {
    page();
    fireEvent.click(await findButton(new RegExp(T("cleanup.selectSafe"))));
    click(T("cleanup.run"));
    click(T("cleanup.confirm"), await dialog());
    await waitFor(() => expect(ran().length).toBe(1));
    const ids = ran()[0] as string[];
    const byId = new Map(cleaners().map((c) => [c.id, c]));
    expect(ids).toContain("user-temp");
    for (const id of ["one", "browser-edge", "dev-maven"]) expect(ids).not.toContain(id);
    for (const id of ids) {
      expect(byId.get(id)!.level).toBe("safe");
      expect(byId.get(id)!.ask).toBeFalsy();
    }
  });

  test("« Nettoyer sans risque » de l'Accueil coche, mais attend le clic de l'utilisateur", async () => {
    page(true);
    await findButton(T("cleanup.run"));
    expect(quickDone).toHaveBeenCalled();
    expect(ran()).toEqual([]);
  });

  test("actualiser garde ce qui est coché, communautaire et « à demander » compris, sauf ce qui est devenu vide", async () => {
    page();
    await findButton(new RegExp(T("cleanup.selectSafe")));
    for (const name of ["Community one", label("dev-maven"), label("user-temp")]) fireEvent.click(box(name));
    await shows(`3 ${T("cleanup.ticked")}`);
    const now = estimates().map((r) => (r.id === "dev-maven" ? { ...r, bytes: 5e9 } : r.id === "user-temp" ? { ...r, bytes: 0 } : r));
    answer("estimate_cleaners", () => [...now, { ...now[0], id: "one", bytes: 7e8 }]);
    click(T("cleanup.refresh"));
    await shows(`2 ${T("cleanup.ticked")}`);
    expect(box("Community one").checked).toBe(true);
    expect(box(label("dev-maven")).checked).toBe(true);
    click(T("cleanup.selectNone"));
    await hides(`2 ${T("cleanup.ticked")}`);
  });

  test("appli ouverte ou droits admin manquants : case bloquée avec la raison", async () => {
    page();
    await shows(`${T("cleanup.closeFirst")} msedge.exe`);
    expect(box(label("browser-edge")).disabled).toBe(true);
    const admin = cleaners().find((c) => c.admin && c.level === "safe")!;
    expect(box(admin.label.en).disabled).toBe(true);
    await shows(T("cleanup.needsAdmin"));
  });

  test("éléments vides masqués, visibles sur demande ; filtre du catalogue communautaire", async () => {
    page();
    await findButton(new RegExp(T("cleanup.selectSafe")));
    expect(document.body.textContent).not.toContain("Community two");
    fireEvent.click(box(T("cleanup.showEmpty")));
    await shows("Community two");
    const search = document.querySelector<HTMLInputElement>('input[type="search"]')!;
    fireEvent.change(search, { target: { value: "ONE" } });
    await hides("Community two");
    fireEvent.change(search, { target: { value: "nothing like this" } });
    await shows(T("filter.none"));
  });

  test("« automatiser » passe la sélection, ou tout ce qui est sans risque", async () => {
    page();
    await findButton(new RegExp(T("cleanup.selectSafe")));
    click(T("cleanup.automate"));
    expect(automate.mock.calls[0][0]).toContain("user-temp");
    expect(automate.mock.calls[0][0]).not.toContain("one");
    fireEvent.click(box(label("thumbnails")));
    click(T("cleanup.automate"));
    expect(automate.mock.calls[1][0]).toEqual(["thumbnails"]);
  });
});

describe("nettoyage", () => {
  async function choose(id: string) {
    page();
    await findButton(new RegExp(T("cleanup.selectSafe")));
    fireEvent.click(box(label(id)));
  }

  test("annuler ne lance rien ; l'aperçu non plus", async () => {
    await choose("user-temp");
    click(T("cleanup.run"));
    let d = await dialog();
    expect(d.textContent).toContain(T("cleanup.permanent"));
    expect(d.textContent).toContain(label("user-temp"));
    click(T("common.cancel"), d);
    await noDialog();
    click(T("cleanup.run"));
    click(T("preview.button"), await dialog());
    d = await dialog();
    expect(d.textContent).toContain(T("preview.title"));
    await waitFor(() => expect(sent("preview_cleaners")).toEqual([{ ids: ["user-temp"] }]));
    await waitFor(() => button(T("preview.openFull"), d));
    click(T("report.close"), d);
    await noDialog();
    expect(ran()).toEqual([]);
  });

  test("écran de fin : gagné, ignorés, erreurs, et le lien vers le Journal", async () => {
    let free = 100;
    answer("list_drives", () => [{ root: "C:\\", kind: "fixed", total: 1000 * 1024 ** 3, free: (free += 50) * 1024 ** 3 }]);
    answer("run_cleaners", () => [
      { id: "user-temp", files: 3, bytes: 1024 ** 3, skipped: 4, blocked_by: [], output: null, error: null },
      { id: "thumbnails", files: 0, bytes: 0, skipped: 0, blocked_by: [], output: null, error: "Access denied" },
    ]);
    page();
    fireEvent.click(await findButton(new RegExp(T("cleanup.selectSafe"))));
    click(T("cleanup.run"));
    click(T("cleanup.confirm"), await dialog());
    await shows(T("cleanup.results"));
    // Il en manque : l'utilisateur a cliqué sur Arrêter.
    await shows(T("cleanup.stopped"));
    await shows("Access denied");
    await shows("1.0 GB");
    await shows("150.0 GB → 200.0 GB");
    click(`${T("home.see")} : ${T("nav.journal")}`);
    expect(go).toHaveBeenCalledWith("journal");
    click(T("cleanup.back"));
    await findButton(new RegExp(T("cleanup.selectSafe")));
  });

  test("pendant le nettoyage : fenêtre d'attente, progression, Arrêter demandé une fois, Échap ignoré", async () => {
    let end = (_: unknown) => {};
    answer("run_cleaners", () => new Promise((r) => (end = r)));
    await choose("user-temp");
    click(T("cleanup.run"));
    click(T("cleanup.confirm"), await dialog());
    await waitFor(() => expect(ran().length).toBe(1));
    act(() => emit("action-progress", { done: 0, total: 2, label: "user-temp", deletion: { path: "C:\\Temp\\deep\\a.tmp", files: 12, bytes: 2048 } }));
    const d = await dialog();
    expect(d.textContent).toContain(`1 / 2 · ${label("user-temp")}`);
    expect(d.textContent).toContain("a.tmp");
    expect(d.textContent).toContain("2.0 KB");
    expect(fireEvent(d, new Event("cancel", { cancelable: true }))).toBe(false);
    click(T("busy.stop"), d);
    expect(button(T("busy.stop"), d).disabled).toBe(true);
    expect(sent("cancel_action").length).toBe(1);
    await act(async () => end([]));
    await shows(T("cleanup.stopped"));
    await noDialog();
  });

  test("échec complet : l'erreur s'affiche, la sélection reste", async () => {
    answer("run_cleaners", () => {
      throw "Another cleanup is running";
    });
    await choose("user-temp");
    click(T("cleanup.run"));
    click(T("cleanup.confirm"), await dialog());
    await shows("Another cleanup is running");
    expect(box(label("user-temp")).checked).toBe(true);
  });
});

describe("nettoyage lourd", () => {
  const heavy = cleaners().find((c) => c.level === "heavy")!;
  async function open() {
    answer("list_cleaners", () => ({ elevated: true, cleaners: cleaners() }));
    answer("estimate_cleaners", () => cleaners().map((c) => ({ id: c.id, files: 1, bytes: 1e9, skipped: 0, blocked_by: [], output: null, error: null })));
    page();
    const card = await waitFor(() => {
      const c = [...document.querySelectorAll<HTMLElement>(".cleaner")].find((x) => x.textContent!.includes(heavy.label.en) && x.querySelector(".btn-danger"));
      if (!c) throw new Error("not yet");
      return c;
    });
    await waitFor(() => expect(button(T("cleanup.heavyRun"), card).disabled).toBe(false));
    click(T("cleanup.heavyRun"), card);
    return dialog();
  }

  test("bloqué tant que la conséquence n'est pas acceptée ; annuler oublie l'accord", async () => {
    const d = await open();
    const run = button(T("cleanup.heavyRun"), d);
    expect(run.disabled).toBe(true);
    expect(box(T("cleanup.restoreFirst"), d).checked).toBe(true);
    fireEvent.click(box(T("cleanup.heavyAck"), d));
    expect(run.disabled).toBe(false);
    click(T("common.cancel"), d);
    await noDialog();
    expect(sent("create_restore_point")).toEqual([]);
    expect(ran()).toEqual([]);
  });

  test("point de restauration d'abord, puis ce nettoyage seulement", async () => {
    answer("create_restore_point", () => ({ status: "created" }));
    const d = await open();
    fireEvent.click(box(T("cleanup.heavyAck"), d));
    click(T("cleanup.heavyRun"), d);
    await waitFor(() => expect(ran()).toEqual([[heavy.id]]));
    await shows(T("cleanup.restoreCreated"));
  });

  test("point récent réutilisé : l'écran de fin dit lequel", async () => {
    answer("create_restore_point", () => ({ status: "recent", ts: 1_795_000_000 }));
    const d = await open();
    fireEvent.click(box(T("cleanup.heavyAck"), d));
    click(T("cleanup.heavyRun"), d);
    await shows(T("cleanup.restoreRecent"));
  });

  test("point impossible : rien ne part sans un second accord", async () => {
    answer("create_restore_point", () => {
      throw "System protection is off";
    });
    const d = await open();
    fireEvent.click(box(T("cleanup.heavyAck"), d));
    click(T("cleanup.heavyRun"), d);
    await shows("System protection is off");
    expect(ran()).toEqual([]);
    const ask = await dialog();
    click(T("cleanup.noRestoreContinue"), ask);
    await waitFor(() => expect(ran()).toEqual([[heavy.id]]));
  });

  test("point impossible puis Annuler : rien n'est supprimé", async () => {
    answer("create_restore_point", () => ({ status: "failed", detail: "log\nno space" }));
    const d = await open();
    fireEvent.click(box(T("cleanup.heavyAck"), d));
    click(T("cleanup.heavyRun"), d);
    await shows("no space");
    click(T("common.cancel"), await dialog());
    await noDialog();
    expect(ran()).toEqual([]);
  });

  test("sans point de restauration : seulement si l'utilisateur décoche la case", async () => {
    const d = await open();
    fireEvent.click(box(T("cleanup.heavyAck"), d));
    fireEvent.click(box(T("cleanup.restoreFirst"), d));
    click(T("cleanup.heavyRun"), d);
    await waitFor(() => expect(ran()).toEqual([[heavy.id]]));
    expect(sent("create_restore_point")).toEqual([]);
    expect(within(document.body).queryByText(T("cleanup.restoreCreated"))).toBeNull();
  });
});
