// @vitest-environment jsdom
// Mon PC, Journal et Paramètres.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { demoJournal, health, startupView } from "../demo/data";
import { programs, programSizes, systemInfo } from "../demo/extras";
import { setLang } from "../i18n/useT";
import type { Leftover } from "../lib/api";
import { openUrl, revealItemInDir } from "../test/opener";
import { answer, sent } from "../test/tauri";
import { box, button, click, dialog, findButton, hides, noDialog, shows, sortName, T } from "../test/ui";
import { Health } from "./Health";
import { Journal } from "./Journal";
import { Programs } from "./Programs";
import { Settings } from "./Settings";
import { Startup } from "./Startup";
import { Updates } from "./Updates";

const boom = () => {
  throw "disk on fire";
};
const now = Math.floor(Date.now() / 1000);
beforeEach(() => setLang("en"));
/** Carte par son titre. */
const card = (title: string) => within(document.body).getByRole("heading", { name: title }).closest<HTMLElement>(".card")!;
const settle = () => act(() => new Promise((r) => setTimeout(r, 20)));

describe("Programmes", () => {
  const left = (path: string, more: Partial<Leftover> = {}): Leftover => ({ path, name: "x", place: "appdata", size: 1024 ** 2, modified: now, trashable: true, warning: null, ...more });
  const row = (name: string) => [...document.querySelectorAll<HTMLElement>(".programs li")].find((l) => l.querySelector("strong")?.textContent === name)!;

  test("désinstaller : confirmation, désinstalleur officiel, puis les restes de ce programme", async () => {
    const p = programs()[0];
    let list = programs();
    answer("list_programs", () => list);
    answer("uninstall_program", () => undefined);
    answer("find_leftovers_for", () => [left("C:\\Users\\alex\\AppData\\Local\\Gone"), left("C:\\ProgramData\\Gone", { trashable: false, place: "programdata" })]);
    answer("trash_leftovers", (a) => ({ files: 1, bytes: 1, failed: (a.paths as string[]).map((x) => `${x}: in use`) }));
    vi.useFakeTimers({ shouldAdvanceTime: true });
    render(<Programs />);
    await waitFor(() => expect(row(p.name)).toBeTruthy());
    click(T("programs.uninstall"), row(p.name));
    click(T("common.cancel"), await dialog());
    await noDialog();
    expect(sent("uninstall_program")).toEqual([]);
    click(T("programs.uninstall"), row(p.name));
    click(T("programs.uninstall"), await dialog());
    await shows(T("programs.launched"));
    expect(sent("uninstall_program")).toEqual([{ id: p.id }]);
    await shows(T("programs.uninstalling"));
    await act(() => vi.advanceTimersByTimeAsync(3100));
    list = list.slice(1);
    await act(() => vi.advanceTimersByTimeAsync(3100));
    vi.useRealTimers();
    await shows(T("leftovers.forTitle").replace("{name}", p.name));
    expect(sent("find_leftovers_for")).toEqual([{ id: p.id }]);
    const c = card(T("leftovers.forTitle").replace("{name}", p.name));
    // Le dossier de ProgramData est signalé seulement.
    expect(box("ProgramData", c).disabled).toBe(true);
    expect(box("ProgramData", c).checked).toBe(false);
    click(new RegExp(`^${T("trash.button")}`), c);
    click(T("trash.confirm"), await dialog());
    await waitFor(() => expect(c.textContent).toContain("in use"));
    expect(sent("trash_leftovers")).toEqual([{ paths: ["C:\\Users\\alex\\AppData\\Local\\Gone"] }]);
    // Bloqué : il reste dans la liste, coché.
    expect(box("Local\\Gone", c).checked).toBe(true);
  });

  test("désinstallé sans restes ; désinstalleur introuvable", async () => {
    const p = programs()[0];
    let list = programs();
    answer("list_programs", () => list);
    answer("uninstall_program", boom);
    answer("find_leftovers_for", () => []);
    vi.useFakeTimers({ shouldAdvanceTime: true });
    render(<Programs />);
    await waitFor(() => expect(row(p.name)).toBeTruthy());
    click(T("programs.uninstall"), row(p.name));
    click(T("programs.uninstall"), await dialog());
    await shows("disk on fire");
    answer("uninstall_program", () => undefined);
    click(T("programs.uninstall"), row(p.name));
    click(T("programs.uninstall"), await dialog());
    await shows(T("programs.uninstalling"));
    list = list.slice(1);
    await act(() => vi.advanceTimersByTimeAsync(3100));
    vi.useRealTimers();
    await shows(T("leftovers.forNone"));
  });

  test("recherche, tris, colonnes : au moins une des deux tailles reste", async () => {
    render(<Programs />);
    await waitFor(() => expect(document.querySelectorAll(".programs li").length).toBeGreaterThan(5));
    await hides(T("programs.measuring"));
    for (const k of ["sort.name", "sort.publisher", "programs.installed", "programs.lastUsed", "programs.declaredCol", "programs.measured"] as const) fireEvent.click(within(document.querySelector<HTMLElement>(".programs")!).getByRole("button", { name: sortName(k) }));
    fireEvent.click(box(T("programs.showMeasured")));
    expect(box(T("programs.showDeclared")).disabled).toBe(true);
    fireEvent.click(box(T("programs.showMeasured")));
    fireEvent.click(within(document.querySelector<HTMLElement>(".programs")!).getByRole("button", { name: sortName("programs.declaredCol") }));
    fireEvent.click(box(T("programs.showDeclared")));
    expect(box(T("programs.showMeasured")).disabled).toBe(true);
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: programs()[2].name.toUpperCase() } });
    expect(document.querySelectorAll(".programs li strong").length).toBe(1);
    expect(programSizes().length).toBe(programs().length);
  });

  test("restes : recherche, Corbeille, avertissement Android, carte dépliée depuis l'Accueil", async () => {
    answer("find_leftovers", () => [left("C:\\Users\\alex\\.android", { warning: "android", place: "profile" }), left("C:\\Users\\alex\\AppData\\Local\\Old")]);
    answer("trash_leftovers", (a) => ({ files: (a.paths as string[]).length, bytes: 1 }));
    render(<Programs revealLeftovers />);
    await shows(T("leftovers.warn.android"));
    const c = card(T("leftovers.title"));
    expect((c as HTMLDetailsElement).open).toBe(true);
    click(T("media.selectVisible"), c);
    click(T("cleanup.selectNone"), c);
    fireEvent.click(box("Old", c));
    fireEvent.click(box("Old", c));
    fireEvent.click(box("Old", c));
    fireEvent.click(within(c).getAllByRole("button", { name: T("analyse.open") })[0]);
    expect(revealItemInDir).toHaveBeenCalled();
    click(T("trash.button"), c);
    click(T("trash.confirm"), await dialog());
    await waitFor(() => expect(c.textContent).toContain(T("trash.done")));
    expect(sent("trash_leftovers")).toEqual([{ paths: ["C:\\Users\\alex\\AppData\\Local\\Old"] }]);
    answer("trash_leftovers", boom);
    fireEvent.click(box(".android", c));
    click(T("trash.button"), c);
    click(T("trash.confirm"), await dialog());
    await waitFor(() => expect(c.textContent).toContain("disk on fire"));
    answer("find_leftovers", () => []);
    click(T("dups.again"), c);
    await waitFor(() => expect(c.textContent).toContain(T("leftovers.none")));
  });

  test("entrées fantômes : confirmation, puis liste relue ; refus affiché", async () => {
    const ghosts = [1, 2].map((n) => ({ id: `g${n}`, name: `Ghost ${n}`, version: "1", publisher: "", command: "C:\\gone.exe" }));
    answer("find_ghosts", () => ghosts);
    answer("remove_ghosts", (a) => (a.ids as string[]).length);
    render(<Programs />);
    await shows("Ghost 1");
    const c = card(T("ghosts.title"));
    click(T("media.selectVisible"), c);
    click(T("cleanup.selectNone"), c);
    fireEvent.click(box("Ghost 1", c));
    click(new RegExp(`^${T("ghosts.remove")}`), c);
    click(T("common.cancel"), await dialog());
    await noDialog();
    expect(sent("remove_ghosts")).toEqual([]);
    click(new RegExp(`^${T("ghosts.remove")}`), c);
    click(T("ghosts.remove"), await dialog());
    await waitFor(() => expect(c.textContent).toContain(T("ghosts.removed")));
    expect(sent("remove_ghosts")).toEqual([{ ids: ["g1"] }]);
    answer("remove_ghosts", boom);
    fireEvent.click(box("Ghost 2", c));
    fireEvent.click(box("Ghost 2", c));
    fireEvent.click(box("Ghost 2", c));
    click(new RegExp(`^${T("ghosts.remove")}`), c);
    click(T("ghosts.remove"), await dialog());
    await waitFor(() => expect(c.textContent).toContain("disk on fire"));
  });

  test("applis préinstallées : rien de coché d'office, avertissement, échec partiel, réinstallation par le Store", async () => {
    render(<Programs />);
    await shows("Candy Crush");
    const c = card(T("debloat.title"));
    expect(within(c).getAllByRole("checkbox").some((b) => (b as HTMLInputElement).checked)).toBe(false);
    expect(c.textContent).toContain(T("debloat.warn.xbox"));
    answer("remove_preinstalled", (a) => (a.ids as string[]).map((id, i) => ({ id, error: i ? "0x80070005" : null })));
    fireEvent.click(box("Candy Crush", c));
    fireEvent.click(box("Xbox", c));
    click(new RegExp(`^${T("debloat.remove")}`), c);
    click(T("common.cancel"), await dialog());
    await noDialog();
    expect(sent("remove_preinstalled")).toEqual([]);
    click(new RegExp(`^${T("debloat.remove")}`), c);
    click(T("debloat.remove"), await dialog());
    await waitFor(() => expect(c.textContent).toContain("0x80070005"));
    expect(box("Xbox", c)).toBeTruthy();
    click(T("debloat.reinstall"), c);
    expect(sent("open_store_page")).toEqual([{ family: "king.com.CandyCrushSaga_kgqvnymyfvs32" }]);
    answer("remove_preinstalled", boom);
    fireEvent.click(box("Microsoft News", c));
    fireEvent.click(box("Microsoft News", c));
    fireEvent.click(box("Microsoft News", c));
    click(new RegExp(`^${T("debloat.remove")}`), c);
    click(T("debloat.remove"), await dialog());
    await waitFor(() => expect(c.textContent).toContain("disk on fire"));
  });
});

describe("Démarrage", () => {
  test("Windows et pilotes : désactiver demande confirmation ; les autres non ; les services sont en lecture seule", async () => {
    render(<Startup />);
    const sw = (name: string) => screen.getByRole("switch", { name });
    await screen.findByRole("switch", { name: "Steam" });
    expect(screen.queryByRole("switch", { name: "NVIDIA LocalSystem Container" })).toBeNull();
    fireEvent.click(sw("Steam"));
    await waitFor(() => expect(sent("set_startup")).toEqual([{ id: "reg|HKCU|Steam", enabled: false }]));
    fireEvent.click(sw("SecurityHealth"));
    click(T("common.cancel"), await dialog());
    await noDialog();
    expect(sent("set_startup").length).toBe(1);
    fireEvent.click(sw("SecurityHealth"));
    click(T("startup.disable"), await dialog());
    await waitFor(() => expect(sent("set_startup")[1]).toEqual({ id: "reg|HKLM|SecurityHealth", enabled: false }));
    fireEvent.click(sw("Epic Games Launcher"));
    await waitFor(() => expect(sent("set_startup")[2].enabled).toBe(true));
    answer("set_startup", () => {
      throw "Changing this needs administrator rights";
    });
    await waitFor(() => expect((sw("Discord") as HTMLInputElement).disabled).toBe(false));
    fireEvent.click(sw("Discord"));
    await shows(T("error.admin"));
    expect((sw("Discord") as HTMLInputElement).checked).toBe(true);
  });

  test("sans mesures de démarrage ; programme disparu signalé", async () => {
    const v = startupView();
    answer("list_startup", () => ({ items: v.items.map((i) => ({ ...i, missing: true })), boots: [] }));
    render(<Startup />);
    await shows(T("startup.noBoots"));
    await shows(T("startup.missing"));
  });
});

describe("Santé", () => {
  test("chaque alerte ouvre l'écran de Windows ; DISM réservé à l'admin", async () => {
    answer("open_system_page", () => undefined);
    const { unmount } = render(<Health />);
    fireEvent.click((await screen.findAllByRole("button", { name: T("health.open") }))[0]);
    expect(health().map((h) => h.fix)).toContain(sent("open_system_page")[0].uri);
    expect(button(T("health.dism")).disabled).toBe(true);
    answer("open_system_page", boom);
    fireEvent.click(screen.getAllByRole("button", { name: T("health.open") })[0]);
    await shows("disk on fire");
    unmount();
    answer("health_report", () => ({ items: health().filter((h) => h.status === "ok"), elevated: true }));
    answer("health_dism", () => ({ ...health()[0], id: "dism", group: "system", status: "bad", title: { en: "Component store", fr: "" } }));
    render(<Health />);
    await shows(T("health.allGood"));
    click(T("health.dism"));
    await shows("Component store");
    await shows(`1 ${T("health.attention")}`);
    answer("health_dism", boom);
    click(T("health.dism"));
    await shows("disk on fire");
    click(T("health.run"));
    await settle();
  });
});

describe("Mises à jour", () => {
  test("rien n'est cherché sans clic ; mise à jour d'applis après confirmation, sortie de winget si échec", async () => {
    render(<Updates />);
    await settle();
    expect(sent("windows_updates")).toEqual([]);
    expect(sent("app_updates")).toEqual([]);
    answer("windows_updates", () => ({ updates: [{ title: "KB1", kind: "Software", size: 5e6, mandatory: false }, { title: "GPU", kind: "Driver", size: 0, mandatory: false }], reboot_required: true, last_check: "" }));
    click(T("updates.checkWindows"));
    await shows("KB1");
    await shows(T("updates.rebootRequired"));
    answer("app_updates", () => [
      { name: "Blender", id: "B.B", version: "1", available: "2", self_update: false },
      { name: "Chrome", id: "G.C", version: "1", available: "2", self_update: true },
    ]);
    answer("upgrade_apps", () => [0, "Installer failed with exit code: 5"]);
    click(T("updates.checkApps"));
    await shows("Blender");
    expect(box("Chrome").disabled).toBe(true);
    click(T("media.selectVisible"));
    fireEvent.click(box("Blender"));
    fireEvent.click(box("Blender"));
    click(new RegExp(`^${T("updates.updateSelected")}`));
    click(T("common.cancel"), await dialog());
    await noDialog();
    expect(sent("upgrade_apps")).toEqual([]);
    click(new RegExp(`^${T("updates.updateSelected")}`));
    click(T("updates.updateSelected"), await dialog());
    await shows("exit code: 5");
    expect(sent("upgrade_apps")).toEqual([{ ids: ["B.B"] }]);
    answer("upgrade_apps", boom);
    fireEvent.click(box("Blender"));
    click(new RegExp(`^${T("updates.updateSelected")}`));
    click(T("updates.updateSelected"), await dialog());
    await shows("disk on fire");
  });

  test("à jour ; erreurs ; ouverture de Windows Update", async () => {
    answer("open_windows_update", () => undefined);
    render(<Updates />);
    click(T("updates.checkWindows"));
    await shows(T("updates.windowsUpToDate"));
    click(T("updates.openWindowsUpdate"));
    expect(sent("open_windows_update").length).toBe(1);
    answer("app_updates", () => []);
    click(T("updates.checkApps"));
    await shows(T("updates.appsUpToDate"));
    answer("app_updates", () => {
      throw "winget missing";
    });
    click(T("updates.checkApps"));
    await shows("winget missing");
    answer("windows_updates", () => {
      throw "service stopped";
    });
    click(T("updates.checkWindows"));
    await shows("service stopped");
    answer("open_windows_update", boom);
    click(T("updates.openWindowsUpdate"));
    await shows("disk on fire");
  });

  test("fin de support, pilotes : seulement la page officielle du fabricant, disque en mauvais état", async () => {
    const day = (n: number) => new Date(Date.now() + n * 86_400_000).toISOString().slice(0, 10);
    const gpu = (name: string, vendor: string, driver_date: string) => ({ name, vendor, driver_version: "1", driver_date });
    answer("system_info", () => ({
      ...systemInfo(),
      support_end: day(-3),
      uptime: 9 * 86_400,
      gpus: [gpu("GeForce", "NVIDIA", "20200101"), gpu("Radeon", "AMD", "20991231"), gpu("Iris", "Intel", "bad"), gpu("Basic", "Microsoft", "")],
      disks: [{ name: "A", media: "SSD", health: "Warning", size: 1 }, { name: "B", media: "HDD", health: "", size: 1 }],
    }));
    const { unmount } = render(<Updates />);
    await shows(T("updates.supportEndedHelp"));
    await shows(T("updates.restartHint"));
    const pages = screen.getAllByRole("button", { name: T("updates.vendorPage") });
    expect(pages.length).toBe(3);
    pages.forEach((p) => fireEvent.click(p));
    expect(openUrl.mock.calls.map((c) => new URL(c[0]).hostname)).toEqual(["www.nvidia.com", "www.amd.com", "www.intel.com"]);
    unmount();
    // LTSC : le conseil « installe la nouvelle version » serait faux.
    answer("system_info", () => ({ ...systemInfo(), support_end: day(-3), ltsc: true }));
    const second = render(<Updates />);
    await shows(T("updates.supportEnded"));
    expect(document.body.textContent).not.toContain(T("updates.supportEndedHelp"));
    second.unmount();
    answer("system_info", () => ({ ...systemInfo(), support_end: day(20) }));
    render(<Updates />);
    await shows(T("updates.supportUntil"));
  });
});

describe("Journal", () => {
  test("restaurer, remettre un dossier déplacé, et la description de chaque ligne", async () => {
    answer("restore_trashed", () => ({ files: 2, bytes: 1 }));
    answer("move_back", () => ({ files: 1, bytes: 1 }));
    render(<Journal onlyTasks={false} />);
    await waitFor(() => expect(screen.getAllByRole("button", { name: T("journal.restore") }).length).toBe(2));
    const [trash, move] = screen.getAllByRole("button", { name: T("journal.restore") });
    fireEvent.click(trash);
    await shows(`2 ${T("journal.restoredCount")}`);
    expect((sent("restore_trashed")[0] as { paths: string[] }).paths).toEqual(demoJournal().find((e) => e.action === "trash")!.paths);
    fireEvent.click(move);
    await shows(T("move.backDone"));
    const m = demoJournal().find((e) => e.action === "move")!;
    expect(sent("move_back")).toEqual([{ original: m.paths[0], moved: m.paths[1] }]);
    // Une action échouée n'est jamais décrite comme faite.
    expect(document.body.textContent).not.toContain(T("journal.desc.remove-app"));
    expect(document.body.textContent).toContain("Access denied (0x80070005)");
    click(T("journal.openFile"));
    expect(revealItemInDir).toHaveBeenCalledWith(expect.stringContaining("journal.log"));
  });

  test("échec d'une restauration ; entrée fantôme ; dossier déjà remis ; action d'une autre version", async () => {
    const e = (action: string, more = {}) => ({ ts: 1_795_000_000, action, paths: ["C:\\a", "D:\\a"], files: 0, bytes: 0, skipped: 0, error: null, output: null, ...more });
    answer("read_journal", () => ({ path: "x", entries: [e("trash"), e("ghost-remove", { output: "C:\\g.reg" }), e("move-back", { paths: ["D:\\a", "C:\\a"] }), e("move"), e("future-thing", { paths: Array.from({ length: 60 }, (_, i) => `C:\\${i}`) }), e("clean:not-in-catalog"), e("trash", { ts: 1_700_000_000, error: "full" })] }));
    answer("restore_trashed", () => {
      throw "Refused: C:\\a already exists";
    });
    answer("restore_ghost", () => undefined);
    render(<Journal onlyTasks={false} />);
    await waitFor(() => expect(screen.getAllByRole("button", { name: T("journal.restore") }).length).toBe(2));
    const [trash, ghost] = screen.getAllByRole("button", { name: T("journal.restore") });
    fireEvent.click(trash);
    await shows(T("error.exists"));
    fireEvent.click(ghost);
    await waitFor(() => expect(sent("restore_ghost")).toEqual([{ file: "C:\\g.reg" }]));
    await shows("future-thing");
    await shows("+10");
    await shows("not-in-catalog");
  });

  test("filtre des tâches, journal vide", async () => {
    render(<Journal onlyTasks />);
    await waitFor(() => expect(sent("read_journal")[0]).toEqual({ limit: 200, tasks: true }));
    await shows(T("journal.skip"));
    answer("read_journal", () => ({ path: "x", entries: [] }));
    click(T("journal.all"));
    await shows(T("journal.empty"));
    click(T("journal.auto"));
    await shows(T("journal.emptyAuto"));
  });

  test("déplacement interrompu : réparé sur clic, erreur affichée", async () => {
    let list = [{ action: "move", original: "C:\\V\\R", parked: "C:\\V\\R.kleaner-moving", copy: "D:\\K\\R", ts: 1 }];
    answer("interrupted_moves", () => list);
    answer("recover_move", () => {
      throw "The two folders differ, nothing was changed.";
    });
    render(<Journal onlyTasks={false} />);
    fireEvent.click(await findButton(T("journal.interrupted.repair")));
    await shows(T("error.foldersDiffer"));
    answer("recover_move", () => {
      list = [];
      return "finished";
    });
    click(T("journal.interrupted.repair"));
    await shows(T("journal.interrupted.finished"));
    expect(sent("recover_move")[1]).toEqual({ parked: "C:\\V\\R.kleaner-moving" });
  });

  test("rapport de bug : un fichier local et un ticket vide, aucune donnée dans l'adresse", async () => {
    answer("bug_report", () => "C:\\Users\\alex\\bug.txt");
    render(<Journal onlyTasks={false} />);
    click(T("bug.button"));
    await shows(T("bug.ready"));
    expect(revealItemInDir).toHaveBeenCalledWith("C:\\Users\\alex\\bug.txt");
    expect(openUrl.mock.calls[0][0]).toMatch(/^https:\/\/github\.com\/Swaksm\/Kleaner\/issues\/new\?/);
    expect(openUrl.mock.calls[0][0]).not.toContain("alex");
    answer("bug_report", boom);
    click(T("bug.button"));
    await shows("disk on fire");
  });
});

describe("Paramètres", () => {
  const page = () => render(<Settings onTour={tour} onMoved={moved} />);
  const tour = vi.fn();
  const moved = vi.fn();

  test("langue, thème, mises à jour, rappel, visite", async () => {
    page();
    await settle();
    const [theme, lang] = screen.getAllByRole("combobox");
    fireEvent.change(theme, { target: { value: "dark" } });
    expect(document.documentElement.dataset.theme).toBe("dark");
    fireEvent.click(box(T("update.auto")));
    expect(localStorage.getItem("updateCheck")).toBe("1");
    fireEvent.click(box(T("autostart.reminder")));
    await waitFor(() => expect(sent("set_monthly_reminder")).toEqual([{ on: false }]));
    click(T("tour.replay"));
    click(T("moved.title"));
    expect(tour).toHaveBeenCalled();
    expect(moved).toHaveBeenCalled();
    click(T("update.privacyLink"));
    fireEvent.change(lang, { target: { value: "de" } });
    expect(document.documentElement.lang).toBe("de");
    expect(localStorage.getItem("lang")).toBe("de");
  });

  test("retirer Kleaner demande confirmation", async () => {
    answer("remove_kleaner_data", () => {
      throw 'Turn off "Start with Windows" first';
    });
    page();
    click(T("settings.remove.button"));
    click(T("common.cancel"), await dialog());
    await noDialog();
    expect(sent("remove_kleaner_data")).toEqual([]);
    click(T("settings.remove.button"));
    click(T("settings.remove.button"), await dialog());
    await shows(T("error.autostartFirst"));
  });

  test("démarrage avec Windows en admin, tâche cassée réparée, erreurs", async () => {
    answer("is_elevated", () => true);
    answer("autostart_broken", () => true);
    page();
    fireEvent.click(await findButton(T("autostart.repair")));
    await waitFor(() => expect(sent("set_autostart")).toEqual([{ on: true }]));
    await hides(T("autostart.broken"));
    answer("set_autostart", boom);
    fireEvent.click(box(T("autostart.label")));
    await shows("disk on fire");
    answer("set_monthly_reminder", () => {
      throw "cannot write";
    });
    fireEvent.click(box(T("autostart.reminder")));
    await shows("cannot write");
  });

  test("À propos : vérifier maintenant, liens, version Store sans mise à jour", async () => {
    const { unmount } = page();
    await shows("v1.1.2");
    click(T("update.checkNow"));
    await shows("no network in tests");
    vi.stubGlobal("fetch", vi.fn(() => Promise.resolve({ ok: true, json: () => Promise.resolve([]) })));
    click(T("update.checkNow"));
    await shows(T("update.upToDate"));
    vi.stubGlobal("fetch", vi.fn(() => Promise.resolve({ ok: true, json: () => Promise.resolve([{ tag_name: "v3.0.0", html_url: "", draft: false, prerelease: false }]) })));
    click(T("update.checkNow"));
    await shows(`${T("update.available")} 3.0.0`);
    for (const name of ["swaks", "Winapp2", T("about.github"), T("about.releases")]) click(name);
    expect(openUrl).toHaveBeenCalledTimes(4);
    unmount();
    answer("is_store", () => true);
    page();
    await shows(T("autostart.labelStore"));
    expect(screen.queryByRole("button", { name: T("update.checkNow") })).toBeNull();
    expect(screen.queryByRole("checkbox", { name: T("update.auto") })).toBeNull();
  });
});
