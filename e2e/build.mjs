// Exe de test pour e2e/run.mjs (et son installateur pour e2e/setup.mjs avec l'argument `nsis`) : build debug avec le port DevTools de WebView2 ouvert (jamais dans un exe publié).
// Par la configuration et non par une variable d'environnement : WebView2 l'ignore quand Kleaner est admin, comme sur GitHub.
import { execSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { PORT } from "./lib.mjs";

const { windows } = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8")).app;
// Les premiers réglages sont ceux que Tauri met d'office.
windows[0].additionalBrowserArgs = `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port=${PORT}`;
const file = join(mkdtempSync(join(tmpdir(), "kleaner-e2e-")), "tauri.e2e.json");
writeFileSync(file, JSON.stringify({ app: { windows } }));
execSync(`npm run tauri build -- --debug ${process.argv[2] === "nsis" ? "--bundles nsis" : "--no-bundle"} --config "${file}"`, { stdio: "inherit" });
