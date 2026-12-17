// Pages remplies du mode « demo » : programmes, doublons, photos, mises à jour, aperçu du nettoyage.
import type { AppUpdate, DupGroup, Item, PreviewView, Program, SystemInfo, WinUpdateStatus } from "../lib/api";
import { estimates } from "./data";

const GB = 1024 ** 3;
const MB = 1024 ** 2;
const DAY = 86_400;
const now = Math.floor(Date.now() / 1000);
const P = "C:\\Program Files\\";
const HOME = "C:\\Users\\alex";
const item = (path: string, size: number, days: number): Item => ({ path, size: Math.round(size), modified: now - days * DAY });

// nom, éditeur, version, taille déclarée, taille mesurée, jours depuis le dernier lancement
const APPS: [string, string, string, number, number, number][] = [
  ["Big Game", "Big Studio", "1.8", 0, 38.4 * GB, 214],
  ["Docker Desktop", "Docker Inc.", "4.48.0", 2.4 * GB, 3.1 * GB, 1],
  ["Video Studio", "Studio Labs", "19.2", 1.1 * GB, 2.8 * GB, 167],
  ["Blender", "Blender Foundation", "5.0", 1.2 * GB, 1.3 * GB, 42],
  ["OBS Studio", "OBS Project", "32.0", 380 * MB, 412 * MB, 12],
  ["VLC media player", "VideoLAN", "3.0.21", 180 * MB, 184 * MB, 5],
];
const id = (name: string) => name.toLowerCase().replace(/ /g, "-");
export const programs = (): Program[] =>
  APPS.map(([name, publisher, version, bytes], n) => ({ id: id(name), name, publisher, version, bytes: Math.round(bytes), install_date: `2026${String(3 + n).padStart(2, "0")}14`, location: P + name }));
export const programSizes = () => APPS.map(([name, , , , real, days]) => ({ id: id(name), bytes: Math.round(real), last_used: now - days * DAY }));

const dup = (size: number, ...paths: string[]): DupGroup => ({ size: Math.round(size), wasted: Math.round(size * (paths.length - 1)), files: paths.map((p, n) => item(HOME + p, size, 300 - n * 90)) });
export const duplicates = (): DupGroup[] => [
  dup(2.1 * GB, "\\Videos\\Holiday.mp4", "\\Downloads\\Holiday.mp4"),
  dup(640 * MB, "\\Documents\\Backup.zip", "\\Desktop\\Backup.zip", "\\Downloads\\Backup (1).zip"),
  dup(48 * MB, "\\Music\\Live set.flac", "\\Downloads\\Live set.flac"),
];

// Photos dessinées (aucune vraie image).
const SKY = ["#f2c48d,#b7698f", "#8fc0d8,#d9e6da", "#3b4a78,#c98ba8", "#e9d7a5,#7fa98f", "#6f9fc4,#f0d9c0", "#2c3558,#6c7fb0", "#d99a7a,#f4dfb8", "#a7c9a1,#4f7f78"];
const NAMES = ["Beach", "Lake", "Night", "Meadow", "Mountains", "Stars", "Desert", "Forest"];
export const images = (): Item[] => NAMES.map((n, i) => item(`${HOME}\\Pictures\\${n}.jpg`, (9.4 - i * 0.8) * MB, 40 + i * 55));
export function picture(path: string): string {
  const i = Math.max(0, NAMES.findIndex((n) => path.includes(n)));
  const [a, b] = SKY[i].split(",");
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 200"><defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient></defs>` +
    `<rect width="320" height="200" fill="url(#g)"/><circle cx="${60 + i * 28}" cy="${50 + (i % 3) * 14}" r="20" fill="#fff" opacity=".75"/>` +
    `<path d="M0 150 L${60 + i * 9} ${90 + i * 3} L130 145 L${200 - i * 6} ${84 + i * 4} L320 152 V200 H0z" fill="#1c1917" opacity=".4"/><path d="M0 172 Q90 ${140 + i * 2} 180 170 T320 164 V200 H0z" fill="#1c1917" opacity=".6"/></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

export const systemInfo = (): SystemInfo => ({
  os_name: "Windows 11", os_release: "25H2", os_build: 26200, manufacturer: "PC", model: "Laptop", memory: 16 * GB, bios_version: "1.12", bios_date: "20260312",
  uptime: 2 * DAY, support_end: "2027-10-12", ltsc: false, gpus: [], disks: [{ name: "NVMe SSD", media: "SSD", health: "Healthy", size: 476 * GB }],
});
export const windowsUpdates = (): WinUpdateStatus => ({ updates: [], reboot_required: false, last_check: "2026-12-16 09:12" });
export const appUpdates = (): AppUpdate[] => [
  { name: "Blender", id: "BlenderFoundation.Blender", version: "5.0.0", available: "5.0.1", self_update: false },
  { name: "OBS Studio", id: "OBSProject.OBSStudio", version: "32.0.1", available: "32.0.3", self_update: false },
  { name: "VLC media player", id: "VideoLAN.VLC", version: "3.0.21", available: "3.0.23", self_update: false },
];

export const preview = (ids: string[]): PreviewView => ({
  entries: estimates().filter((r) => ids.includes(r.id)).map((r) => ({ id: r.id, files: r.files, bytes: r.bytes, sample: [] })),
  file: "",
});
