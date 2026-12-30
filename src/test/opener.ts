// Remplace @tauri-apps/plugin-opener dans les tests : rien ne s'ouvre, on vérifie seulement quoi.
import { vi } from "vitest";
export const openUrl = vi.fn((_url: string) => Promise.resolve());
export const revealItemInDir = vi.fn((_path: string) => Promise.resolve());
