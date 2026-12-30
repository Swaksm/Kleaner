import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect } from "vitest";
import en from "../i18n/en.json";
import type { Key } from "../i18n/useT";

/** Texte anglais d'une clé. */
export const T = (k: Key) => en[k];


/** Bouton visible (hors fenêtre fermée) par son texte exact ou un motif. */
export const button = (name: string | RegExp, root: HTMLElement = document.body) =>
  within(root).getByRole("button", { name }) as HTMLButtonElement;
export const click = (name: string | RegExp, root?: HTMLElement) => fireEvent.click(button(name, root));
export const findButton = (name: string | RegExp) => screen.findByRole("button", { name }) as Promise<HTMLButtonElement>;

/** La fenêtre ouverte (une seule à la fois). */
export async function dialog(): Promise<HTMLElement> {
  return waitFor(() => {
    const all = document.querySelectorAll<HTMLElement>("dialog[open]");
    expect(all.length).toBe(1);
    return all[0];
  });
}
export const noDialog = () => waitFor(() => expect(document.querySelector("dialog[open]")).toBeNull());

/** Case à cocher dont l'étiquette contient ce texte. */
export const box = (name: string | RegExp, root: HTMLElement = document.body) =>
  within(root).getByRole("checkbox", { name: typeof name === "string" ? new RegExp(name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")) : name }) as HTMLInputElement;

/** Attend un texte à l'écran, même réparti dans plusieurs éléments. */
export const shows = (s: string) => waitFor(() => expect(document.body.textContent).toContain(s));
export const hides = (s: string) => waitFor(() => expect(document.body.textContent).not.toContain(s));

/** Nom accessible d'un en-tête de tri. */
export const sortName = (k: Key) => `${T("sort.by")} ${T(k)}`;
