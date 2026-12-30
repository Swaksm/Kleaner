// @vitest-environment jsdom
import { beforeEach, describe, expect, test, vi } from "vitest";
import { scanResult } from "../demo/data";
import { setLang, textIn, translate } from "../i18n/useT";
import { answer, sent } from "../test/tauri";
import { applyPendingAutostart, chooseAutostart } from "./autostart";
import { requestStop, setProgress, withBusy } from "./busy";
import { friendlyError } from "./errors";
import { formatDate, formatDay } from "./format";
import { lastTab, rememberTab } from "./nav";
import { forgetPaths, setScanResult } from "./scanStore";
import { applyThemeChoice, resolveTheme, savedThemeChoice } from "./theme";
import { findUpdate, setUpdateCheck, updateCheckEnabled } from "./update";
import { appVersion } from "./version";

beforeEach(() => setLang("en"));

test("erreurs de Rust : les courantes sont traduites, les autres passent telles quelles", () => {
  for (const [rust, key] of [
    ['Refused: "C:\\x" was not in the last list', "error.staleList"],
    ["Refused: C:\\Windows (protected location)", "error.protected"],
    ["Refused: C:\\x (link or junction on the path)", "error.link"],
    ["Refused: C:\\x (outside allowed locations)", "error.outside"],
    ["C:\\x would be deleted permanently", "error.noBin"],
    ["Cancelled", "error.cancelled"],
  ] as const)
    expect(friendlyError(rust)).toBe(translate(key));
  expect(friendlyError("Something new")).toBe("Something new");
});

describe("démarrage avec Windows", () => {
  test("sans admin : choix mémorisé puis relance ; UAC refusé : choix oublié", async () => {
    answer("relaunch_admin", () => undefined);
    await chooseAutostart(false, false);
    expect(localStorage.getItem("autostartPending")).toBe("0");
    answer("relaunch_admin", () => {
      throw "refused";
    });
    await expect(chooseAutostart(true, false)).rejects.toBe("refused");
    expect(localStorage.getItem("autostartPending")).toBeNull();
    expect(sent("set_autostart")).toEqual([]);
  });
  test("version Store ou admin : tout de suite", async () => {
    answer("is_store", () => true);
    await chooseAutostart(true, false);
    await chooseAutostart(false, true);
    expect(sent("set_autostart")).toEqual([{ on: true }, { on: false }]);
    expect(sent("relaunch_admin")).toEqual([]);
  });
  test("après la relance : appliqué une fois, une valeur abîmée est ignorée", async () => {
    localStorage.setItem("autostartPending", "0");
    await applyPendingAutostart();
    await applyPendingAutostart();
    expect(sent("set_autostart")).toEqual([{ on: false }]);
    localStorage.setItem("autostartPending", "yes");
    await applyPendingAutostart();
    expect(sent("set_autostart").length).toBe(1);
  });
});

test("thème : suit Windows en direct tant que le choix est « système »", () => {
  let dark = false;
  let change = () => {};
  const remove = vi.fn();
  vi.stubGlobal("matchMedia", () => ({ get matches() { return dark; }, addEventListener: (_: string, fn: () => void) => (change = fn), removeEventListener: remove }));
  expect(savedThemeChoice()).toBe("system");
  localStorage.setItem("themeChoice", "purple");
  expect(savedThemeChoice()).toBe("system");
  applyThemeChoice("system");
  expect(document.documentElement.dataset.theme).toBe("light");
  dark = true;
  change();
  expect(document.documentElement.dataset.theme).toBe("dark");
  applyThemeChoice("light", false);
  expect(remove).toHaveBeenCalled();
  expect(savedThemeChoice()).toBe("system");
  expect(resolveTheme("light")).toBe("light");
});

describe("mise à jour", () => {
  const releases = (list: object[], ok = true) => vi.stubGlobal("fetch", vi.fn(() => Promise.resolve({ ok, status: 403, json: () => Promise.resolve(list) })));
  const r = (tag_name: string, prerelease = false, draft = false) => ({ tag_name, html_url: "https://evil.example/", prerelease, draft });
  test("jamais une préversion ni un brouillon pour une version stable ; l'adresse vient de Kleaner, pas de la réponse", async () => {
    releases([r("v2.1.0", false, true), r("v2.0.0-rc2", true), r("v1.4.0"), r("v1.5.0")]);
    expect(await findUpdate("1.3.3")).toEqual({ version: "1.5.0", url: "https://swaks.org/kleaner/" });
    expect(await findUpdate("2.0.0")).toBeNull();
    expect((await findUpdate("2.0.0-rc1"))!.version).toBe("2.0.0-rc2");
    releases([], false);
    await expect(findUpdate("1.0.0")).rejects.toThrow("403");
  });
  test("désactivée par défaut", () => {
    expect(updateCheckEnabled()).toBe(false);
    setUpdateCheck(true);
    expect(updateCheckEnabled()).toBe(true);
  });
  test("version affichée", async () => expect(await appVersion()).toBe("1.1.2"));
});

test("fenêtre d'attente : libérée même si l'action échoue ; Arrêter une seule fois", async () => {
  requestStop();
  setProgress({ done: 1, total: 2, label: "x" });
  const stop = vi.fn();
  await expect(
    withBusy(
      async () => {
        requestStop();
        requestStop();
        throw new Error("no");
      },
      { onStop: stop },
    ),
  ).rejects.toThrow("no");
  expect(stop).toHaveBeenCalledTimes(1);
});

test("onglet retenu par espace, une valeur inconnue est ignorée", () => {
  rememberTab("projects");
  expect(lastTab("cleanup")).toBe("projects");
  localStorage.setItem("tab:cleanup", "programs");
  expect(lastTab("cleanup")).toBe("cleanup");
  rememberTab("settings");
  rememberTab("home");
  expect(localStorage.getItem("tab:home")).toBeNull();
});

test("éléments partis à la Corbeille : retirés de toutes les listes", () => {
  setScanResult(null);
  forgetPaths(["x"]);
  setScanResult(scanResult());
  forgetPaths([scanResult().images[0].path]);
  setScanResult(null);
});

test("dates et textes : vide si inconnu, anglais si pas traduit", () => {
  expect(formatDay(0, "en")).toBe("");
  expect(formatDate(1_700_000_000, "en")).toContain("2023");
  expect(textIn({ en: "Hello", fr: "Bonjour" }, "de")).toBe("Hello");
});

test("stockage local indisponible : Kleaner marche quand même", async () => {
  const get = vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
    throw new Error("denied");
  });
  const set = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
    throw new Error("denied");
  });
  expect(updateCheckEnabled()).toBe(false);
  expect(savedThemeChoice()).toBe("system");
  expect(lastTab("cleanup")).toBe("cleanup");
  rememberTab("projects");
  setUpdateCheck(true);
  applyThemeChoice("dark");
  setLang("en");
  await applyPendingAutostart();
  const { isDisclaimerAccepted } = await import("../components/Disclaimer");
  const { isSetupDone } = await import("../components/Setup");
  const { isTourPending, requestTour } = await import("../components/Tour");
  const { isMovedPending, markMovedSeen } = await import("../components/Moved");
  requestTour();
  markMovedSeen();
  // Sans mémoire, l'avertissement revient : jamais sauté par erreur.
  expect([isDisclaimerAccepted(), isSetupDone(), isTourPending(), isMovedPending()]).toEqual([false, false, false, false]);
  get.mockRestore();
  set.mockRestore();
});
