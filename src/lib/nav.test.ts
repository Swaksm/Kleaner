import { expect, test } from "vitest";
import { match, PAGES, sectionOf, SECTIONS, TABS } from "./nav";

test("chaque onglet appartient à un seul espace", () => {
  expect(new Set(PAGES).size).toBe(PAGES.length);
  for (const s of SECTIONS) for (const p of TABS[s]) expect(sectionOf(p)).toBe(s);
  expect(sectionOf("journal")).toBe("journal");
});

test("la recherche ignore accents, majuscules et ordre des mots", () => {
  const all = [{ label: "Doublons · Nettoyage" }, { label: "Santé et sécurité · Mon PC" }];
  expect(match(all, "doublons")).toEqual([all[0]]);
  expect(match(all, "pc SANTE")).toEqual([all[1]]);
  expect(match(all, " ")).toEqual(all);
  expect(match(all, "xyz")).toEqual([]);
});
