// @vitest-environment jsdom
// Pages qui envoient des fichiers à la Corbeille, les libèrent ou les déplacent : jamais sans confirmation, et la liste exacte.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { scanResult } from "../demo/data";
import { duplicates as dups } from "../demo/extras";
import { emit } from "../demo/event";
import { setLang } from "../i18n/useT";
import type { Item } from "../lib/api";
import { setScanResult } from "../lib/scanStore";
import type { Scan } from "../lib/useScan";
import { openUrl, revealItemInDir } from "../test/opener";
import { answer, sent } from "../test/tauri";
import { box, button, click, dialog, findButton, hides, noDialog, shows, sortName, T } from "../test/ui";
import { Advice } from "./Advice";
import { Analyse } from "./Analyse";
import { Duplicates } from "./Duplicates";
import { Media } from "./Media";
import { OneDrive } from "./OneDrive";
import { Projects } from "./Projects";
import { Shortcuts } from "./Shortcuts";

const ok = (a: Record<string, unknown>) => ({ files: (a.paths as string[]).length, bytes: 1024 });
const fail = () => {
  throw 'Refused: "x" was not in the last list';
};
beforeEach(() => {
  setLang("en");
  setScanResult(scanResult());
});
const boxes = () => screen.getAllByRole("checkbox") as HTMLInputElement[];
const DAY = 86_400;
const now = Math.floor(Date.now() / 1000);

describe("Photos et vidéos", () => {
  test("sans analyse : invite à la lancer", () => {
    setScanResult(null);
    render(<Media />);
    expect(document.body.textContent).toContain(T("media.needScan"));
  });

  test("Corbeille : annuler ne fait rien, confirmer envoie exactement la sélection", async () => {
    answer("move_to_trash", ok);
    render(<Media />);
    click(new RegExp(T("media.images")));
    const target = button(T("trash.button"));
    expect(target.disabled).toBe(true);
    fireEvent.click(boxes()[0]);
    fireEvent.click(boxes()[1]);
    fireEvent.click(boxes()[1]);
    const path = scanResult().images[0].path;
    click(T("trash.button"));
    let d = await dialog();
    expect([...d.querySelectorAll(".paths li")].map((l) => l.textContent)).toEqual([path]);
    click(T("common.cancel"), d);
    await noDialog();
    expect(sent("move_to_trash")).toEqual([]);
    click(T("trash.button"));
    d = await dialog();
    click(T("trash.confirm"), d);
    await shows(T("trash.done"));
    expect(sent("move_to_trash")).toEqual([{ paths: [path] }]);
    expect(boxes().length).toBe(scanResult().images.length - 1);

    // Vider la Corbeille : une seconde confirmation.
    click(T("bin.empty"));
    d = await dialog();
    expect(d.textContent).toContain(T("bin.confirm"));
    expect(sent("run_cleaners")).toEqual([]);
    click(T("bin.empty"), d);
    await shows(T("cleanup.freed"));
    expect(sent("run_cleaners")).toEqual([{ ids: ["recycle-bin"] }]);
  });

  test("refus de Rust : message traduit, la liste ne change pas", async () => {
    answer("move_to_trash", fail);
    render(<Media />);
    click(new RegExp(T("media.images")));
    click(T("media.selectVisible"));
    const n = boxes().length;
    click(T("trash.button"));
    click(T("trash.confirm"), await dialog());
    await shows(T("error.staleList"));
    expect(boxes().length).toBe(n);
    click(T("cleanup.selectNone"));
    expect(boxes().some((b) => b.checked)).toBe(false);
  });

  test("liste, tri, recherche, et la vue choisie est retenue", async () => {
    const { unmount } = render(<Media />);
    click(new RegExp(T("media.images")));
    click(T("media.list"));
    const names = () => [...document.querySelectorAll(".media-text strong")].map((s) => s.textContent);
    expect(names()[0]).toBe("Beach.jpg");
    click(sortName("sort.name"));
    expect(names()).toEqual([...names()].sort());
    click(sortName("sort.name"));
    expect(names()).toEqual([...names()].sort().reverse());
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "LAKE" } });
    expect(names()).toEqual(["Lake.jpg"]);
    click(T("analyse.open"));
    expect(revealItemInDir).toHaveBeenCalledWith(expect.stringContaining("Lake.jpg"));
    unmount();
    render(<Media />);
    expect(localStorage.getItem("mediaView")).toBe("list");
    expect(button(T("media.list")).getAttribute("aria-pressed")).toBe("true");
  });

  test("longue liste : 300 à la fois", () => {
    const images: Item[] = Array.from({ length: 450 }, (_, i) => ({ path: `C:\\Users\\alex\\Pictures\\${i}.jpg`, size: i + 1, modified: now }));
    setScanResult({ ...scanResult(), images });
    render(<Media />);
    click(new RegExp(T("media.images")));
    // Sélecteurs simples : chercher par rôle dans des centaines de vignettes prend des secondes sur une machine lente.
    const tiles = () => document.querySelectorAll(".tile-open").length;
    expect(tiles()).toBe(300);
    fireEvent.click([...document.querySelectorAll("button")].find((b) => b.textContent?.startsWith(T("media.more")))!);
    expect(tiles()).toBe(450);
  });

  test("visionneuse : suivant, précédent, clavier, zoom, format illisible, lecteur par défaut", async () => {
    answer("open_media", () => undefined);
    render(<Media />);
    click(new RegExp(T("media.images")));
    fireEvent.click(document.querySelectorAll(".tile-open")[0]);
    const d = await dialog();
    expect(button(new RegExp(T("viewer.prev")), d).disabled).toBe(true);
    click(new RegExp(T("viewer.next")), d);
    expect(d.textContent).toContain("Lake.jpg");
    fireEvent.keyDown(d, { key: "ArrowRight" });
    expect(d.textContent).toContain("Night.jpg");
    fireEvent.keyDown(d, { key: "ArrowLeft" });
    click(new RegExp(T("viewer.prev")), d);
    fireEvent.keyDown(d, { key: "ArrowLeft" });
    expect(d.textContent).toContain("Beach.jpg");
    const img = await within(d).findByRole("img");
    fireEvent.click(img);
    expect(d.querySelector(".zoom")).not.toBeNull();
    fireEvent.error(img);
    expect(d.textContent).toContain(T("viewer.unsupported"));
    fireEvent.click(within(d).getAllByRole("button", { name: T("viewer.openDefault") })[0]);
    expect(sent("open_media")).toEqual([{ path: scanResult().images[0].path }]);
    click(T("analyse.open"), d);
    expect(revealItemInDir).toHaveBeenCalled();
    fireEvent.click(d, { clientX: -5, clientY: -5 });
    await noDialog();
  });

  test("fichier disparu : la visionneuse le dit", async () => {
    answer("preview_media", () => {
      throw "File not found";
    });
    render(<Media />);
    fireEvent.click(document.querySelectorAll(".tile-open")[0]);
    const d = await dialog();
    await waitFor(() => expect(d.textContent).toContain("File not found"));
    click(T("report.close"), d);
    await noDialog();
  });

  test("vidéo lue dans Kleaner", async () => {
    render(<Media />);
    fireEvent.click(document.querySelectorAll(".tile-open")[0]);
    const d = await dialog();
    await waitFor(() => expect(d.querySelector("video")).not.toBeNull());
    const video = d.querySelector("video")!;
    fireEvent.error(video);
    expect(d.textContent).toContain(T("viewer.unsupported"));
    fireEvent.error(document.querySelector(".thumb video")!);
  });
});

describe("Doublons", () => {
  const search = async () => {
    render(<Duplicates />);
    click(T("dups.search"));
    await findButton(T("dups.keepOldest"));
  };

  test("une copie reste toujours : la dernière ne peut pas être cochée", async () => {
    await search();
    const group = document.querySelectorAll<HTMLElement>(".dup-group")[1];
    const files = within(group).getAllByRole("checkbox") as HTMLInputElement[];
    expect(files.length).toBe(3);
    fireEvent.click(files[0]);
    fireEvent.click(files[1]);
    expect(files[2].disabled).toBe(true);
    fireEvent.click(files[0]);
    expect(files[2].disabled).toBe(false);
  });

  test("« garder la plus ancienne » : la première de chaque groupe reste, et le groupe réduit disparaît", async () => {
    answer("move_to_trash", ok);
    await search();
    click(T("dups.keepOldest"));
    click(T("trash.button"));
    click(T("trash.confirm"), await dialog());
    await shows(T("trash.done"));
    const paths = (sent("move_to_trash")[0] as { paths: string[] }).paths;
    expect(paths).toEqual(dups().flatMap((g) => g.files.slice(1).map((f) => f.path)));
    for (const g of dups()) expect(paths).not.toContain(g.files[0].path);
    await shows(T("dups.none"));
  });

  test("progression, annulation, refus, nouvelle analyse", async () => {
    let end = (_: unknown) => {};
    answer("find_duplicates", () => new Promise((r) => (end = r)));
    render(<Duplicates />);
    click(T("dups.search"));
    act(() => emit("dup-progress", { done: 1, total: 4 }));
    await shows("25 %");
    answer("cancel_duplicates", () => undefined);
    click(T("common.cancel"));
    expect(sent("cancel_duplicates").length).toBe(1);
    await act(async () => end(dups()));
    await findButton(T("dups.keepOldest"));
    click(T("dups.keepOldest"));
    click(T("cleanup.selectNone"));
    fireEvent.click(screen.getAllByRole("button", { name: T("analyse.open") })[0]);
    expect(revealItemInDir).toHaveBeenCalled();
    answer("move_to_trash", () => {
      throw 'Refused: "x" is the last copy left';
    });
    click(T("dups.keepOldest"));
    click(T("trash.button"));
    click(T("trash.confirm"), await dialog());
    await shows(T("error.lastCopy"));
    act(() => setScanResult({ ...scanResult(), duration_ms: 5 }));
    await findButton(T("dups.search"));
    answer("find_duplicates", () => {
      throw "cancelled by user";
    });
    click(T("dups.search"));
    await shows("cancelled by user");
  });

  test("sans analyse", () => {
    setScanResult(null);
    render(<Duplicates />);
    expect(document.body.textContent).toContain(T("media.needScan"));
  });
});

describe("Projets", () => {
  const recent = { path: "C:\\Users\\alex\\Projects\\live\\node_modules", kind: "node" as const, size: 9, project: "C:\\Users\\alex\\Projects\\live", project_modified: now - DAY };
  beforeEach(() => setScanResult({ ...scanResult(), artifacts: [...scanResult().artifacts, recent] }));

  test("suppression définitive annoncée, commande de reconstruction affichée, projet en cours jamais coché d'office", async () => {
    answer("delete_artifacts", () => ({ id: "", files: 3, bytes: 1024, skipped: 2, blocked_by: [], output: null, error: null }));
    render(<Projects />);
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "0" } });
    await shows(T("projects.recent"));
    click(T("media.selectVisible"));
    expect(box(recent.path).checked).toBe(false);
    click(T("projects.delete"));
    let d = await dialog();
    expect(d.textContent).toContain(T("projects.permanent"));
    expect(d.textContent).toContain("cargo build");
    click(T("common.cancel"), d);
    await noDialog();
    expect(sent("delete_artifacts")).toEqual([]);
    click(T("projects.delete"));
    d = await dialog();
    click(T("projects.delete"), d);
    await shows(`2 ${T("journal.skipped")}`);
    const paths = (sent("delete_artifacts")[0] as { paths: string[] }).paths;
    expect(paths.sort()).toEqual(scanResult().artifacts.map((a) => a.path).sort());
    await hides("game-jam");
  });

  test("refus, tri, rien à montrer, sans analyse", async () => {
    answer("delete_artifacts", fail);
    const { unmount } = render(<Projects />);
    for (const k of ["projects.project", "projects.kind", "projects.lastChange", "sort.size"] as const) click(sortName(k));
    fireEvent.click(boxes()[0]);
    fireEvent.click(boxes()[0]);
    fireEvent.click(boxes()[0]);
    click(T("projects.delete"));
    click(T("projects.delete"), await dialog());
    await shows(T("error.staleList"));
    click(T("cleanup.selectNone"));
    fireEvent.click(screen.getAllByRole("button", { name: T("analyse.open") })[0]);
    expect(revealItemInDir).toHaveBeenCalled();
    unmount();
    setScanResult({ ...scanResult(), artifacts: [] });
    render(<Projects />);
    await shows(T("projects.none"));
    act(() => setScanResult(null));
    await shows(T("media.needScan"));
  });
});

describe("Conseils", () => {
  test("fichiers à la Corbeille après confirmation ; les jeux passent par Steam", async () => {
    answer("trash_advice", ok);
    answer("uninstall_steam_game", () => undefined);
    render(<Advice />);
    await findButton(T("media.selectVisible"));
    click(T("media.selectVisible"));
    click(T("trash.button"));
    const d = await dialog();
    expect(d.querySelectorAll(".paths li").length).toBe(2);
    expect(d.textContent).not.toContain("Big Game");
    click(T("trash.confirm"), d);
    await shows(T("trash.done"));
    expect((sent("trash_advice")[0] as { paths: string[] }).paths.length).toBe(2);
    click(T("advice.uninstall"));
    expect(sent("uninstall_steam_game")).toEqual([{ appId: 1 }]);
  });

  test("refus, puis recherche vide", async () => {
    answer("trash_advice", fail);
    answer("uninstall_steam_game", () => {
      throw "Steam not found";
    });
    render(<Advice />);
    await findButton(T("media.selectVisible"));
    fireEvent.click(boxes()[0]);
    fireEvent.click(boxes()[0]);
    fireEvent.click(boxes()[0]);
    click(T("trash.button"));
    click(T("trash.confirm"), await dialog());
    await shows(T("error.staleList"));
    click(T("advice.uninstall"));
    await shows("Steam not found");
    click(T("cleanup.selectNone"));
    fireEvent.click(screen.getAllByRole("button", { name: T("analyse.open") })[0]);
    answer("find_advice", () => []);
    click(T("dups.again"));
    await shows(T("advice.none"));
  });
});

describe("Raccourcis cassés", () => {
  const list = [
    { path: "C:\\Users\\alex\\Desktop\\Old.lnk", target: "C:\\Old\\old.exe", place: "desktop", modified: now, machine: false },
    { path: "C:\\ProgramData\\Start\\Gone.lnk", target: "C:\\Gone\\g.exe", place: "startmenu", modified: now, machine: true },
  ];
  test("ceux de tous les comptes demandent l'admin et ne partent pas", async () => {
    answer("find_shortcuts", () => list);
    answer("trash_shortcuts", ok);
    render(<Shortcuts />);
    await findButton(T("media.selectVisible"));
    expect(boxes()[1].disabled).toBe(true);
    click(T("media.selectVisible"));
    click(T("trash.button"));
    click(T("trash.confirm"), await dialog());
    await shows(T("trash.done"));
    expect(sent("trash_shortcuts")).toEqual([{ paths: [list[0].path] }]);
  });

  test("en admin tout est possible ; refus affiché", async () => {
    answer("is_elevated", () => true);
    answer("find_shortcuts", () => list);
    answer("trash_shortcuts", fail);
    render(<Shortcuts />);
    await waitFor(() => expect(boxes()[1].disabled).toBe(false));
    fireEvent.click(boxes()[1]);
    fireEvent.click(boxes()[1]);
    fireEvent.click(boxes()[1]);
    click(T("trash.button"));
    click(T("trash.confirm"), await dialog());
    await shows(T("error.staleList"));
    fireEvent.click(screen.getAllByRole("button", { name: T("analyse.open") })[0]);
    expect(revealItemInDir).toHaveBeenCalledWith(list[0].path);
  });
});

describe("OneDrive", () => {
  const files = [
    { path: "C:\\Users\\alex\\OneDrive\\big.mp4", size: 5e9, modified: now, pinned: false, provider: "OneDrive" },
    { path: "C:\\Users\\alex\\OneDrive\\keep.zip", size: 3e9, modified: now - DAY, pinned: true, provider: "OneDrive" },
    { path: "C:\\Users\\alex\\Dropbox\\a.iso", size: 1e9, modified: now - 2 * DAY, pinned: false, provider: "Dropbox" },
  ];
  test("les fichiers « toujours garder » ne sont pas cochés d'office ; confirmation avant de libérer", async () => {
    answer("onedrive_files", () => files);
    answer("onedrive_free", ok);
    render(<OneDrive />);
    await shows("big.mp4");
    click(T("media.selectVisible"));
    expect(boxes().filter((b) => b.checked).length).toBe(2);
    click(T("onedrive.free"));
    click(T("common.cancel"), await dialog());
    await noDialog();
    expect(sent("onedrive_free")).toEqual([]);
    click(T("onedrive.free"));
    click(T("onedrive.free"), await dialog());
    await shows(T("onedrive.freed"));
    expect(sent("onedrive_free")).toEqual([{ paths: [files[0].path, files[2].path] }]);
    await hides("big.mp4");
  });

  test("tri, refus, liste vide", async () => {
    answer("onedrive_files", () => files);
    answer("onedrive_free", fail);
    render(<OneDrive />);
    await shows("big.mp4");
    for (const k of ["sort.name", "sort.date", "sort.size"] as const) click(sortName(k));
    fireEvent.click(boxes()[0]);
    fireEvent.click(boxes()[0]);
    fireEvent.click(boxes()[0]);
    click(T("onedrive.free"));
    click(T("onedrive.free"), await dialog());
    await shows(T("error.staleList"));
    click(T("cleanup.selectNone"));
    fireEvent.click(screen.getAllByRole("button", { name: T("analyse.open") })[0]);
    answer("onedrive_files", () => []);
    click(T("cleanup.refresh"));
    await shows(T("onedrive.none"));
  });
});

describe("Fichiers, vue d'ensemble", () => {
  const scanner = (more: Partial<Scan> = {}): Scan => ({ progress: null, error: null, drives: [], roots: new Set(), setRoots: vi.fn(), start: vi.fn(), canStart: true, ...more }) as Scan;
  const big = (path: string, size = 5e9, days = 1): Item => ({ path, size, modified: now - days * DAY });
  const personal = "C:\\Users\\alex\\Videos\\Rushes";

  test("sans analyse, ou pendant : pas de liste", () => {
    setScanResult(null);
    const onScan = vi.fn();
    const { unmount } = render(<Analyse scan={scanner()} onScan={onScan} />);
    click(T("home.scan"));
    expect(onScan).toHaveBeenCalled();
    unmount();
    render(<Analyse scan={scanner({ progress: { files: 1, bytes: 1, denied: 0, start: Date.now() } })} onScan={onScan} />);
    expect(document.body.textContent).toContain(T("analyse.running"));
  });

  test("aucune suppression depuis ces listes ; filtres, tris, fiche, et « tout afficher »", async () => {
    const many = Array.from({ length: 60 }, (_, i) => big(`C:\\Data\\file${i}.bin`, 1000 + i, i * 30));
    setScanResult({ ...scanResult(), top_files: [...scanResult().top_files, ...many], denied: 4, fast: true, full_access: true, cancelled: true });
    render(<Analyse scan={scanner({ drives: [{ root: "C:\\", kind: "fixed", total: 100, free: 42 }] })} onScan={vi.fn()} />);
    await waitFor(() => expect(document.querySelectorAll(".verdict-tag").length).toBeGreaterThan(5));
    expect(screen.queryByRole("button", { name: T("trash.button") })).toBeNull();
    expect(document.body.textContent).toContain(`4 ${T("analyse.denied")}`);
    const files = () => document.querySelectorAll(".items.grid-5")[0].querySelectorAll("li .path").length;
    expect(files()).toBe(50);
    fireEvent.click(screen.getAllByRole("button", { name: T("analyse.showAll") })[0]);
    expect(files()).toBe(many.length + scanResult().top_files.length);
    fireEvent.click(screen.getAllByRole("button", { name: T("analyse.showLess") })[0]);
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "pagefile" } });
    expect(files()).toBe(1);
    for (const k of ["sort.name", "verdict.col", "sort.date", "sort.size"] as const) fireEvent.click(screen.getAllByRole("button", { name: sortName(k) })[0]);
    fireEvent.click(document.querySelector(".verdict-tag")!);
    const d = await dialog();
    expect(d.textContent).toContain("C:\\pagefile.sys");
    click(T("analyse.open"), d);
    expect(revealItemInDir).toHaveBeenCalledWith("C:\\pagefile.sys");
    click(T("report.close"), d);
    await noDialog();
    fireEvent.change(screen.getByRole("combobox", { name: T("verdict.col") }), { target: { value: "safe" } });
    fireEvent.change(screen.getByRole("combobox", { name: T("sort.date") }), { target: { value: "730" } });
    await waitFor(() => expect(screen.getAllByText(T("filter.none")).length).toBe(2));
  });

  test("élément inconnu : Kleaner le dit et propose une règle, sans nom d'utilisateur dans l'adresse", async () => {
    setScanResult({ ...scanResult(), top_files: [big("C:\\Users\\alex\\Tools\\mystery-tool\\data.bin")], top_dirs: [] });
    render(<Analyse scan={scanner()} onScan={vi.fn()} />);
    fireEvent.click(await findButton(T("verdict.short.unknown")));
    click(T("rule.propose"), await dialog());
    const url = String(openUrl.mock.calls[0][0]);
    expect(url).toContain("mystery-tool");
    expect(url).not.toContain("alex");
  });

  test("carte du disque : entrer, revenir, ouvrir", async () => {
    render(<Analyse scan={scanner()} onScan={vi.fn()} />);
    const map = document.querySelector<HTMLElement>(".diskmap")!;
    fireEvent.click(map.querySelector(".enter")!);
    expect(map.querySelectorAll(".crumbs .link").length).toBe(2);
    click(T("analyse.open"), map);
    expect(revealItemInDir).toHaveBeenCalled();
    fireEvent.click(map.querySelectorAll(".crumbs .link")[1]);
    click(T("map.all"), map);
    expect(map.querySelectorAll(".crumbs .link").length).toBe(1);
    // Anneau : survol et clavier.
    const legend = document.querySelectorAll(".legend-row")[0];
    fireEvent.focus(legend);
    expect(legend.className).toContain("active");
    fireEvent.blur(legend);
    fireEvent.mouseEnter(legend);
    fireEvent.mouseLeave(legend);
    const arc = document.querySelector(".donut-arc")!;
    fireEvent.mouseEnter(arc);
    fireEvent.mouseLeave(arc);
  });

  test("rapport pour une IA : montré, copié ou enregistré, jamais envoyé", async () => {
    answer("save_report", () => "C:\\r.md");
    const writeText = vi.fn((_: string) => Promise.resolve());
    vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });
    render(<Analyse scan={scanner()} onScan={vi.fn()} />);
    click(T("report.button"));
    const d = await dialog();
    await waitFor(() => expect(button(T("report.save"), d).disabled).toBe(false));
    click(T("report.copy"), d);
    await shows(T("report.copied"));
    expect(writeText.mock.calls[0][0]).not.toContain("alex");
    click(T("report.save"), d);
    await waitFor(() => expect(revealItemInDir).toHaveBeenCalledWith("C:\\r.md"));
    writeText.mockImplementation(() => Promise.reject(new Error("no clipboard")));
    click(T("report.copy"), d);
    await shows("no clipboard");
    answer("save_report", () => {
      throw "read-only disk";
    });
    click(T("report.save"), d);
    await shows("read-only disk");
    expect(fetch).not.toHaveBeenCalled();
    click(T("report.close"), d);
    await noDialog();
    vi.unstubAllGlobals();
  });

  describe("déplacer un dossier", () => {
    const start = vi.fn();
    async function open() {
      setScanResult({ ...scanResult(), top_files: [], top_dirs: [big(personal), big("C:\\Windows\\WinSxS")] });
      answer("explain_paths", (a) => (a.paths as string[]).map((path) => ({ path, verdict: "personal", source: "rule", rule: "x", cleaner: null, what: { en: "", fr: "" }, consequence: { en: "", fr: "" }, howto: { en: "", fr: "" }, locked: false })));
      start.mockClear();
      render(<Analyse scan={scanner({ start })} onScan={vi.fn()} />);
      // Seulement un sous-dossier personnel, jamais Windows.
      await waitFor(() => expect(screen.getAllByRole("button", { name: T("move.button") }).length).toBe(1));
      click(T("move.button"));
      return dialog();
    }

    test("vérifié, copié avec progression, Échap ignoré pendant la copie", async () => {
      let end = (_: unknown) => {};
      answer("move_folder", () => new Promise((r) => (end = r)));
      answer("cancel_move", () => undefined);
      const d = await open();
      click(T("move.confirm"), await waitFor(() => (button(T("move.confirm"), d), d)));
      expect(sent("move_folder")).toEqual([{ path: personal, root: "D:\\" }]);
      act(() => emit("move-progress", { done: 1024 ** 3, total: 38_600_000_000 }));
      await waitFor(() => expect(d.textContent).toContain("1.0 GB /"));
      fireEvent(d, new Event("cancel", { cancelable: true }));
      expect(d.hasAttribute("open")).toBe(true);
      click(T("common.cancel"), d);
      expect(sent("cancel_move").length).toBe(1);
      await act(async () => end([{ files: 1, bytes: 1 }, "D:\\Kleaner moved\\Videos\\Rushes"]));
      await waitFor(() => expect(d.textContent).toContain(T("move.done")));
      click(T("analyse.open"), d);
      expect(revealItemInDir).toHaveBeenCalledWith("D:\\Kleaner moved\\Videos\\Rushes");
      click(T("move.close"), d);
      await noDialog();
      expect(start).toHaveBeenCalled();
    });

    test("pas de place : on ne peut pas confirmer ; aucun disque ; refus ; copie échouée", async () => {
      answer("plan_move", () => ({ source: personal, files: 1, bytes: 9e9, targets: [{ root: "D:\\", dest: "D:\\x", free: 9e9 }, { root: "E:\\", dest: "E:\\x", free: 9e10 }] }));
      answer("move_folder", () => {
        throw "The copy of a.mp4 differs";
      });
      const d = await open();
      const radios = await waitFor(() => {
        const r = within(d).getAllByRole("radio") as HTMLInputElement[];
        expect(r.length).toBe(2);
        return r;
      });
      expect(radios[0].disabled).toBe(true);
      expect(radios[1].checked).toBe(true);
      click(T("move.confirm"), d);
      await waitFor(() => expect(d.textContent).toContain("The copy of a.mp4 differs"));
      click(T("move.close"), d);
      await noDialog();
      expect(start).not.toHaveBeenCalled();
      answer("plan_move", () => ({ source: personal, files: 1, bytes: 9e9, targets: [] }));
      click(T("move.button"));
      let again = await dialog();
      await waitFor(() => expect(again.textContent).toContain(T("move.noTarget")));
      expect(button(T("move.confirm"), again).disabled).toBe(true);
      fireEvent(again, new Event("cancel", { cancelable: true }));
      await noDialog();
      answer("plan_move", () => {
        throw "Refused: C:\\x (a program is installed there)";
      });
      click(T("move.button"));
      again = await dialog();
      await waitFor(() => expect(again.textContent).toContain(T("error.programInside")));
    });
  });
});
