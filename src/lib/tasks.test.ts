import { expect, test } from "vitest";
import en from "../i18n/en.json";
import type { Key } from "../i18n/useT";
import catalog from "../../src-tauri/cleaners.json";
import { appName, fromTemplate, inTime, skipText, TEMPLATES, whenText } from "./tasks";

const t = (k: Key) => en[k];
const allowed = catalog
  .filter((c) => c.level === "safe" && c.mode === "delete" && !("ask" in c && c.ask))
  .map((c) => ({ id: c.id, close: (c as { close?: string[] }).close ?? [] }));

test("chaque modèle donne une tâche complète, avec des nettoyages permis", () => {
  for (const id of TEMPLATES) {
    const task = fromTemplate(id, id, allowed);
    expect(task.clean.length, id).toBeGreaterThan(0);
    expect(task.clean, id).not.toContain("dev-maven");
    if (task.when.type === "close") expect(task.when.apps).toContain("chrome.exe");
  }
});

test("textes des déclencheurs", () => {
  expect(whenText({ type: "weekly", day: "sunday", time: "20:00", catchUp: true }, t, "en")).toContain("Sunday");
  expect(whenText({ type: "every", every: 6, unit: "hours" }, t, "en")).toContain("6");
  expect(whenText({ type: "close", apps: ["chrome.exe"] }, t, "en")).toContain("Google Chrome");
});

test("raisons d'un passage sauté", () => {
  expect(skipText("close:chrome.exe, firefox.exe", t)).toContain("Google Chrome, Firefox");
  expect(skipText("battery", t)).toBe(en["task.skip.battery"]);
  expect(appName("Discord.exe")).toBe("Discord");
});

test("prochain passage", () => {
  expect(inTime(3 * 86_400, "en", 0)).toBe("in 3 days");
  expect(inTime(1200, "en", 0)).toBe("in 20 minutes");
});
