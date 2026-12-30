// @vitest-environment jsdom
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, test, vi } from "vitest";
import App from "./App";
import { scanResult } from "./demo/data";
import { emit } from "./demo/event";
import { setLang } from "./i18n/useT";
import { setScanResult } from "./lib/scanStore";
import { DOWNLOAD_PAGE } from "./lib/update";
import { openUrl } from "./test/opener";
import { answer, sent } from "./test/tauri";
import { box, button, click, dialog, findButton, noDialog, shows, T } from "./test/ui";

const ready = () => {
  localStorage.setItem("disclaimerAccepted", "1");
  localStorage.setItem("setupDone", "1");
  localStorage.setItem("movedSeen", "1");
};
beforeEach(() => {
  setScanResult(null);
  setLang("en");
});
const h1 = () => document.querySelector("main h1")?.textContent;
const key = (k: string, more = {}) => fireEvent.keyDown(window, { key: k, ...more });
const settle = () => act(() => new Promise((r) => setTimeout(r, 20)));

describe("premier lancement", () => {
  test("rien n'est accessible avant d'avoir accepté l'avertissement, puis l'assistant, puis la visite", async () => {
    render(<App />);
    expect(document.querySelector("nav")).toBeNull();
    const accept = button(T("disclaimer.accept"));
    expect(accept.disabled).toBe(true);
    key("1", { ctrlKey: true });
    expect(document.querySelector("nav")).toBeNull();
    fireEvent.click(box(T("disclaimer.read")));
    fireEvent.click(accept);

    // Assistant : la vérification de mise à jour est décochée d'office.
    await shows(T("setup.title"));
    await settle();
    expect(box(T("update.auto")).checked).toBe(false);
    expect(box(T("autostart.label")).checked).toBe(false);
    click("Français");
    expect(document.documentElement.lang).toBe("fr");
    click("English");
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "dark" } });
    expect(document.documentElement.dataset.theme).toBe("dark");
    click(T("update.privacyLink"));
    expect(openUrl).toHaveBeenCalledWith("https://swaks.org/kleaner/privacy/");
    click(T("setup.finish"));

    // Nouvelle installation : la visite, jamais « Ce qui a bougé ».
    await shows(T("tour.welcomeTitle"));
    expect(localStorage.getItem("movedSeen")).toBe("1");
    expect(localStorage.getItem("updateCheck")).toBe("0");
    expect(sent("set_autostart")).toEqual([]);
    expect(sent("relaunch_admin")).toEqual([]);
  });

  test("démarrer avec Windows choisi dans l'assistant : relance en admin demandée", async () => {
    localStorage.setItem("disclaimerAccepted", "1");
    answer("relaunch_admin", () => undefined);
    render(<App />);
    await settle();
    fireEvent.click(box(T("autostart.label")));
    fireEvent.click(box(T("update.auto")));
    click(T("setup.finish"));
    await waitFor(() => expect(sent("relaunch_admin").length).toBe(1));
    expect(localStorage.getItem("autostartPending")).toBe("1");
    expect(localStorage.getItem("updateCheck")).toBe("1");
  });
});

describe("visite et nouveautés", () => {
  test("visite : clavier, retour, fin, et l'appli derrière ne réagit plus", async () => {
    ready();
    localStorage.setItem("tour", "pending");
    render(<App />);
    expect(document.querySelector(".shell")!.hasAttribute("inert")).toBe(true);
    click(T("tour.start"));
    key("ArrowRight");
    await shows("3 / 8");
    click(T("tour.prev"));
    await shows("2 / 8");
    key("ArrowLeft");
    await shows("1 / 8");
    for (let i = 0; i < 7; i++) key("ArrowRight");
    await shows("8 / 8");
    act(() => window.dispatchEvent(new Event("resize")));
    click(T("tour.done"));
    expect(localStorage.getItem("tour")).toBe("done");
    expect(document.querySelector(".shell")!.hasAttribute("inert")).toBe(false);
  });

  test("Échap ferme la visite", async () => {
    ready();
    localStorage.setItem("tour", "pending");
    render(<App />);
    key("Escape");
    await waitFor(() => expect(document.querySelector(".tour")).toBeNull());
  });

  test("mise à jour depuis la 1.x : « Ce qui a bougé », une seule fois, et ses liens", async () => {
    ready();
    localStorage.removeItem("movedSeen");
    render(<App />);
    const d = await dialog();
    expect(d.textContent).toContain(T("moved.title"));
    fireEvent.click(within(d).getAllByRole("button", { name: T("analyse.open") })[3]);
    await noDialog();
    expect(h1()).toBe(T("nav.pc"));
    expect(localStorage.getItem("movedSeen")).toBe("1");
  });
});

describe("navigation", () => {
  test("Ctrl+1…5 ouvre l'espace au dernier onglet ; Ctrl+Alt et Ctrl+Maj n'ouvrent rien", async () => {
    ready();
    render(<App />);
    key("3", { ctrlKey: true });
    expect(h1()).toBe(T("nav.cleanup"));
    fireEvent.click(screen.getByRole("tab", { name: T("nav.projects") }));
    key("1", { ctrlKey: true });
    expect(h1()).toBe(T("nav.home"));
    key("2", { ctrlKey: true, altKey: true });
    key("2", { ctrlKey: true, shiftKey: true });
    expect(h1()).toBe(T("nav.home"));
    key("3", { ctrlKey: true });
    expect(screen.getByRole("tab", { name: T("nav.projects") }).getAttribute("aria-selected")).toBe("true");
  });

  test("onglets au clavier : flèches en boucle, Début, Fin", async () => {
    ready();
    render(<App />);
    key("5", { ctrlKey: true });
    const list = screen.getByRole("tablist");
    const on = () => within(list).getAllByRole("tab").findIndex((t) => t.getAttribute("aria-selected") === "true");
    fireEvent.keyDown(list, { key: "ArrowLeft" });
    expect(on()).toBe(3);
    fireEvent.keyDown(list, { key: "ArrowRight" });
    expect(on()).toBe(0);
    fireEvent.keyDown(list, { key: "End" });
    expect(on()).toBe(3);
    fireEvent.keyDown(list, { key: "Home" });
    expect(on()).toBe(0);
    fireEvent.keyDown(list, { key: "x" });
    expect(on()).toBe(0);
    await settle();
  });

  test("Ctrl+K : cherche sans accents, flèches et Entrée, et ne s'ouvre pas deux fois", async () => {
    ready();
    render(<App />);
    key("k", { ctrlKey: true });
    const d = await dialog();
    key("5", { ctrlKey: true });
    expect(h1()).toBe(T("nav.home"));
    const input = within(d).getByRole("combobox");
    fireEvent.change(input, { target: { value: "zzz" } });
    expect(d.textContent).toContain(T("search.none"));
    fireEvent.keyDown(input, { key: "Enter" });
    fireEvent.change(input, { target: { value: "cleanup" } });
    fireEvent.keyDown(input, { key: "ArrowDown" });
    fireEvent.keyDown(input, { key: "ArrowUp" });
    fireEvent.keyDown(input, { key: "Enter" });
    await noDialog();
    expect(h1()).toBe(T("nav.cleanup"));
    key("k", { ctrlKey: true });
    const again = await dialog();
    const options = within(again).getAllByRole("option");
    fireEvent.mouseMove(options[2]);
    expect(options[2].getAttribute("aria-selected")).toBe("true");
    fireEvent.click(within(again).getByRole("option", { name: T("task.new") }));
    await shows(T("wizard.what"));
  });

  test("F5 et Ctrl+R relancent l'analyse sans recharger la fenêtre, et pas deux fois", async () => {
    ready();
    render(<App />);
    await settle();
    expect(key("F5")).toBe(false);
    await settle();
    expect(key("r", { ctrlKey: true })).toBe(false);
    await settle();
    expect(sent("start_scan")).toEqual([{ roots: ["C:\\", "D:\\"] }]);
    await shows(T("analyse.running"));
    click(T("busy.stop"));
    expect(sent("cancel_scan").length).toBe(1);
    act(() => emit("scan-done", scanResult()));
    await shows(T("home.safe"));
  });

  test("analyse refusée par Rust : l'erreur s'affiche et le bouton revient", async () => {
    ready();
    answer("start_scan", () => {
      throw "A scan is already running";
    });
    render(<App />);
    await settle();
    click(T("home.scan"));
    await shows("A scan is already running");
    expect(button(T("home.scan")).disabled).toBe(false);
  });

  test("le menu Actualiser et les fichiers lâchés ne peuvent pas remplacer Kleaner", () => {
    ready();
    render(<App />);
    expect(fireEvent.contextMenu(document.body)).toBe(false);
    expect(fireEvent.dragOver(document.body)).toBe(false);
    expect(fireEvent.drop(document.body)).toBe(false);
  });
});

describe("Accueil", () => {
  test("le nettoyage sans risque coche mais ne lance rien", async () => {
    ready();
    setScanResult(scanResult());
    render(<App />);
    fireEvent.click(await findButton(T("home.quickClean")));
    await findButton(T("cleanup.run"));
    expect(h1()).toBe(T("nav.cleanup"));
    expect(sent("run_cleaners")).toEqual([]);
  });

  test("chaque ligne mène à sa page", async () => {
    ready();
    setScanResult(scanResult());
    answer("onedrive_roots", () => ["C:\\Users\\alex\\OneDrive"]);
    render(<App />);
    for (const [name, section] of [
      [T("home.rec.bigFiles"), T("nav.files")],
      [T("home.rec.duplicates"), T("nav.cleanup")],
      [T("home.rec.leftovers"), T("nav.pc")],
      [T("home.rec.projects"), T("nav.cleanup")],
      [T("home.rec.onedrive"), T("nav.files")],
      [T("nav.auto"), T("nav.auto")],
      [T("nav.journal"), T("nav.journal")],
    ]) {
      key("1", { ctrlKey: true });
      fireEvent.click(await findButton(`${T("home.see")} : ${name}`));
      expect(h1()).toBe(section);
      await settle();
    }
  });

  test("choix des disques : aucun coché, l'analyse est bloquée", async () => {
    ready();
    render(<App />);
    await settle();
    fireEvent.click(box("C:\\"));
    fireEvent.click(box("D:\\"));
    expect(button(T("home.scan")).disabled).toBe(true);
    fireEvent.click(box("D:\\"));
    click(T("home.scan"));
    await waitFor(() => expect(sent("start_scan")).toEqual([{ roots: ["D:\\"] }]));
    act(() => emit("scan-done", scanResult()));
  });
});

describe("droits admin et mise à jour", () => {
  test("relance en admin refusée : message lisible", async () => {
    ready();
    answer("relaunch_admin", () => {
      throw "This Windows account is not an administrator";
    });
    render(<App />);
    click(T("admin.relaunch"));
    await shows(T("error.standardAccount"));
  });

  test("déjà admin : le choix de démarrage fait avant la relance s'applique une seule fois", async () => {
    ready();
    localStorage.setItem("autostartPending", "1");
    answer("is_elevated", () => true);
    render(<App />);
    await shows(T("admin.badge"));
    await waitFor(() => expect(sent("set_autostart")).toEqual([{ on: true }]));
    expect(localStorage.getItem("autostartPending")).toBeNull();
  });

  const release = (tag: string) => ({ ok: true, json: () => Promise.resolve([{ tag_name: tag, html_url: "", draft: false, prerelease: false }]) });

  test("vérification de mise à jour : jamais sans l'accord de l'utilisateur, jamais dans la version Store", async () => {
    ready();
    const { unmount } = render(<App />);
    await settle();
    expect(fetch).not.toHaveBeenCalled();
    unmount();
    localStorage.setItem("updateCheck", "1");
    answer("is_store", () => true);
    render(<App />);
    await settle();
    expect(fetch).not.toHaveBeenCalled();
  });

  test("version portable : le bandeau ouvre la page de téléchargement", async () => {
    ready();
    localStorage.setItem("updateCheck", "1");
    vi.stubGlobal("fetch", vi.fn(() => Promise.resolve(release("v9.9.9"))));
    render(<App />);
    fireEvent.click(await findButton(`${T("update.download")} →`));
    expect(openUrl).toHaveBeenCalledWith(DOWNLOAD_PAGE);
    expect(sent("install_update")).toEqual([]);
  });

  test("version installée : un clic installe ; en cas d'échec, la page de téléchargement", async () => {
    ready();
    localStorage.setItem("updateCheck", "1");
    vi.stubGlobal("fetch", vi.fn(() => Promise.resolve(release("v9.9.9"))));
    answer("is_installed", () => true);
    answer("install_update", () => {
      throw "Checksum mismatch";
    });
    render(<App />);
    fireEvent.click(await findButton(`${T("update.install")} 9.9.9`));
    await shows(T("update.installFailed"));
    expect(sent("install_update")).toEqual([{ version: "9.9.9" }]);
    await findButton(`${T("update.download")} →`);
  });
});
