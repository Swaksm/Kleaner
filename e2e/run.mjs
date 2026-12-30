// Test de bout en bout : pilote le vrai kleaner.exe par le port DevTools de WebView2, sans pilote ni dépendance.
// Usage : npm run e2e:build puis npm run e2e
// Données de Kleaner et fichiers temporaires dans un bac à sable : ni les réglages ni le Temp du PC ne sont touchés.
// KLEANER_E2E_DESTRUCTIVE=1 : lance aussi un vrai nettoyage et crée une photo de test (machine jetable uniquement).
import { execFileSync, spawn } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { PORT } from "./port.mjs";

const exe = resolve(process.argv[2] ?? "src-tauri/target/debug/kleaner.exe");
const destructive = process.env.KLEANER_E2E_DESTRUCTIVE === "1";
const box = mkdtempSync(join(tmpdir(), "kleaner-e2e-"));
const temp = join(box, "Temp");
mkdirSync(temp);
const env = { ...process.env, LOCALAPPDATA: box, TEMP: temp, TMP: temp, WEBVIEW2_USER_DATA_FOLDER: join(box, "webview") };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let failures = 0;
const step = async (name, fn, required) => {
  const t = Date.now();
  try {
    await fn();
    console.log(`  ok   ${name} (${Date.now() - t} ms)`);
  } catch (e) {
    failures++;
    console.log(`  FAIL ${name}: ${e.message}`);
    // Ce que l'utilisateur voyait à ce moment-là.
    console.log(`       ${await ui.run("document.body.innerText.slice(0, 600).replace(/\\s*\\n\\s*/g, ' | ')").catch((x) => x.message)}`);
    if (required) throw new Error("la suite n'a pas de sens : arrêt");
  }
};
const assert = (cond, msg) => {
  if (!cond) throw new Error(msg);
};
async function until(what, fn, timeout = 15_000) {
  const end = Date.now() + timeout;
  for (;;) {
    const v = await fn();
    if (v) return v;
    if (Date.now() > end) throw new Error(`${what} (rien après ${timeout / 1000} s)`);
    await sleep(100);
  }
}

/** La page de Kleaner : `run` évalue du JavaScript, `mouse` envoie un vrai clic. */
async function connect() {
  const url = await until("fenêtre de Kleaner", async () => {
    const list = await fetch(`http://127.0.0.1:${PORT}/json/list`).then((r) => r.json(), () => []);
    return list.find((x) => x.type === "page" && !x.url.startsWith("devtools"))?.webSocketDebuggerUrl;
  }, 60_000);
  const ws = new WebSocket(url);
  await new Promise((ok, ko) => ((ws.onopen = ok), (ws.onerror = () => ko(new Error("DevTools injoignable")))));
  const waiting = new Map();
  let id = 0;
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    waiting.get(d.id)?.(d);
    waiting.delete(d.id);
  };
  const send = (method, params) =>
    new Promise((ok, ko) => {
      waiting.set(++id, (d) => (d.error ? ko(new Error(d.error.message)) : ok(d.result)));
      ws.send(JSON.stringify({ id, method, params }));
    });
  return {
    async run(expression) {
      const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
      if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text ?? "erreur dans la page");
      return r.result.value;
    },
    async mouse(x, y) {
      for (const type of ["mousePressed", "mouseReleased"]) await send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
    },
    close: () => ws.close(),
  };
}
const invoke = (cmd, args = {}) => ui.run(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`);

/** Éléments visibles (les onglets cachés restent dans la page) dont le texte contient `text`. */
const find = (sel, text = "") => `[...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => e.checkVisibility() && e.textContent.includes(${JSON.stringify(text)}))`;
const count = (sel, text) => ui.run(`${find(sel, text)}.length`);
const sees = (sel, text, timeout) => until(`« ${sel} ${text ?? ""} » absent`, async () => (await count(sel, text)) > 0, timeout);
const quiet = (timeout) => until("recherche trop longue", async () => (await count(".loading")) === 0, timeout);
/** Clic de souris au milieu de l'élément, une fois actif, immobile et sans rien par-dessus. */
async function click(sel, text, timeout) {
  let last;
  const at = await until(`« ${sel} ${text ?? ""} » pas cliquable`, async () => {
    const p = await ui.run(`(() => {
      const e = ${find(sel, text)}[0];
      if (!e || e.disabled) return null;
      e.scrollIntoView({ block: "center", behavior: "instant" });
      const r = e.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2;
      const top = document.elementFromPoint(x, y);
      return top && (e.contains(top) || top.contains(e)) ? [x, y] : null;
    })()`);
    const still = p && last && p[0] === last[0] && p[1] === last[1];
    last = p;
    return still ? p : null;
  }, timeout);
  // Un clic envoyé pendant que la fenêtre s'ouvre peut se perdre : on vérifie qu'il est arrivé dans la page.
  for (let i = 1; ; i++) {
    await ui.run(`window.e2eClick = false; addEventListener("click", () => (window.e2eClick = true), { capture: true, once: true })`);
    await ui.mouse(...at);
    if (await until("", () => ui.run("window.e2eClick"), 3000).catch(() => false)) return;
    if (i === 3) throw new Error(`clic sur « ${sel} ${text ?? ""} » jamais arrivé dans la page`);
    console.log(`       clic perdu sur « ${sel} ${text ?? ""} » (${await ui.run("document.visibilityState + ', focus ' + document.hasFocus()")}), renvoyé`);
  }
}
/** Un espace de la barre latérale, puis un de ses onglets : `nav("pc", "startup")`. */
const nav = async (section, tab) => {
  await click(`.sidebar [data-tour=nav-${section}]`);
  if (tab) await click(`.tabs [data-tab=${tab}]`);
};
const h1 = () => ui.run(`${find(".content h1")}[0]?.textContent`);
const title = (want) => until(`titre « ${want} »`, async () => (await h1()) === want);

// Modules de Windows seulement : ceux de PowerShell 7, hérités quand il lance ce script, cassent Windows PowerShell.
const ps = (c) => execFileSync("powershell", ["-NoProfile", "-Command", `$env:PSModulePath="$PSHOME\\Modules"; ${c}`], { encoding: "utf8" }).trim();
const running = () => app.exitCode === null;
const closeWindow = () => ps(`(Get-Process -Id ${app.pid}).CloseMainWindow()`);
function tempFile(name, days) {
  const f = join(temp, name);
  writeFileSync(f, Buffer.alloc(1024 * 1024));
  const t = Date.now() / 1000 - days * 86_400;
  utimesSync(f, t, t);
  return f;
}

// Photo de test pour la visionneuse : un PNG 1×1 valide, rallongé pour la liste des photos (≥ 50 Ko).
const picture = join(process.env.USERPROFILE, "Pictures", "kleaner-e2e");
if (destructive) {
  mkdirSync(picture, { recursive: true });
  const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==", "base64");
  writeFileSync(join(picture, "e2e.png"), Buffer.concat([png, Buffer.alloc(60 * 1024)]));
}

const app = spawn(exe, [], { env, stdio: "ignore" });
let ui;
try {
  ui = await connect();

  await step("avertissement du premier lancement", async () => {
    await click(".disclaimer input[type=checkbox]");
    await click(".disclaimer button", "Continue");
  }, true);

  await step("assistant, puis visite guidée passée", async () => {
    await click(".setup button", "Finish");
    await click("button", "Skip the tour");
    await title("Home");
  }, true);

  await step("programmes : liste lue dans le registre", async () => {
    await nav("pc", "programs");
    await sees(".items.programs li", "", 30_000);
  });

  await step("restes de programmes : recherche", async () => {
    // Long sur les machines de GitHub : Kleaner y mesure en même temps des dizaines de Go d'outils.
    await until("pas de résultat", () => ui.run(`${find("details.fold summary", "Leftovers")}.some((e) => /\\d found/.test(e.textContent))`), 400_000);
  });

  await step("nettoyage : estimations et simulation", async () => {
    await nav("cleanup", "cleanup");
    tempFile("old-by-hand.tmp", 40);
    await click("button", "Tick risk-free items", 120_000);
    await click("button", "Preview the exact list");
    await sees("dialog[open] .preview-entry", "", 120_000);
    await click("dialog[open] button", "Close");
  });

  if (destructive) {
    await step("nettoyage réel + journal", async () => {
      await click("button", "Clean selection");
      await click("dialog[open] button", "Clean");
      await until("vieux fichier temporaire supprimé", () => !existsSync(join(temp, "old-by-hand.tmp")), 180_000);
      await until("fin du nettoyage", async () => (await count("dialog[open]")) === 0, 180_000);
      const { entries } = await invoke("read_journal", { limit: 100 });
      assert(entries.some((e) => e.action === "clean:user-temp" && e.files > 0), "pas de ligne clean:user-temp au journal");
    });
  }

  await step("analyse complète des disques", async () => {
    await nav("home");
    await click("button", "Scan my PC");
    await sees("button", "Scan again", 600_000);
    await nav("files", "analyse");
    await sees(".donut");
    await sees(".verdict-tag:not(.muted)", "", 120_000);
  });

  if (destructive) {
    await step("visionneuse : la photo de test s'affiche", async () => {
      await nav("files", "media");
      await click(".content button", "Photos ·");
      await until("photo de test absente", () => ui.run(`${find(".tile-open")}.some((e) => e.outerHTML.includes("e2e"))`));
      await ui.run(`${find(".tile-open")}.find((e) => e.outerHTML.includes("e2e")).click()`);
      await until("image non chargée", () => ui.run(`(document.querySelector("dialog[open] .viewer-stage img")?.naturalWidth ?? 0) > 0`));
      await click("dialog[open] button", "Close");
    });
  }

  await step("accueil : recommandations après l'analyse", async () => {
    await nav("home");
    await sees(".recs li", "", 120_000);
  });

  await step("mises à jour : machine et applis", async () => {
    await nav("pc", "updates");
    await sees(".content", "BIOS", 60_000);
    await click("button", "Check app updates");
    await quiet(180_000);
  });

  await step("démarrage : programmes lus", async () => {
    await nav("pc", "startup");
    await sees(".items.grid-startup li", "", 120_000);
  });

  await step("santé : bilan en lecture seule", async () => {
    await nav("pc", "health");
    await until("bilan vide", async () => (await count(".items.grid-health li")) > 3, 120_000);
  });

  await step("raccourcis cassés et conseils : recherches", async () => {
    await nav("cleanup", "shortcuts");
    await quiet(120_000);
    await nav("cleanup", "advice");
    await quiet(120_000);
  });

  await step("applis préinstallées et entrées fantômes : lecture seule", async () => {
    await nav("pc", "programs");
    await quiet(180_000);
    await click("details.fold:not([open]) summary", "Preinstalled apps");
    await until("ni liste ni message", async () => (await count(".grid-preinstalled li")) + (await count("p", "No app from the list is installed.")) > 0, 60_000);
  });

  await step("automatisation : essai à blanc d'un modèle, rien d'enregistré", async () => {
    await nav("auto");
    await click(".templates button");
    await click(".wizard-foot button", "Cancel");
    await sees(".templates");
    assert((await invoke("list_tasks")).tasks.length === 0, "une tâche a été enregistrée");
  });

  await step("paramètres : passage en français", async () => {
    await nav("settings");
    await title("Settings");
    const choose = (l) =>
      ui.run(`(() => { const s = document.querySelector("select:has(option[value=fr])");
        Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(s, "${l}");
        s.dispatchEvent(new Event("change", { bubbles: true })); })()`);
    await choose("fr");
    await title("Paramètres");
    await choose("en");
    await title("Settings");
  });

  // --- Tâches automatiques, dans le bac à sable ---
  const options = { minAgeDays: 7, recycleBinMinAgeDays: 30, minFreeMb: 0, skipOnBattery: false, skipDuringGame: false, notify: "never" };
  const task = { name: "E2E", clean: ["user-temp"], when: { type: "close", apps: ["vivaldi.exe"] }, options };
  const old = tempFile("old.tmp", 40);
  const recent = tempFile("recent.tmp", 2);
  let id;

  await step("tâche : aperçu limité au bac à sable, interdits refusés", async () => {
    const { entries } = await invoke("preview_task", { task });
    const paths = entries.flatMap((e) => e.sample.map((s) => s.path.toLowerCase()));
    assert(paths.some((p) => p.endsWith("\\old.tmp")) && !paths.some((p) => p.endsWith("\\recent.tmp")), paths.join(", "));
    assert(paths.every((p) => p.includes("kleaner-e2e-")), `hors du bac à sable : ${paths.join(", ")}`);
    for (const bad of ["C:\\Windows", "windows-old", "nope"]) {
      const r = await invoke("save_task", { task: { ...task, clean: [bad] }, enabled: true }).then(() => "acceptée", () => "refusée");
      assert(r === "refusée", `tâche sur ${bad} ${r}`);
    }
    id = await invoke("save_task", { task, enabled: true });
  });

  await step("tâche : se lance à la fermeture d'une appli, garde le fichier récent", async () => {
    assert(id, "tâche pas enregistrée");
    const fake = join(box, "vivaldi.exe");
    copyFileSync(join(process.env.SystemRoot, "System32", "PING.EXE"), fake);
    const vivaldi = spawn(fake, ["-n", "15", "127.0.0.1"], { stdio: "ignore" });
    const closed = new Promise((r) => vivaldi.on("exit", r));
    await sleep(3000);
    assert(existsSync(old), "supprimé alors que l'appli était ouverte");
    await closed;
    await until("ancien fichier pas supprimé", () => !existsSync(old), 60_000);
    assert(existsSync(recent), "fichier récent supprimé");
    await until("passage pas noté", async () => (await invoke("read_journal", { limit: 50, tasks: true })).entries.some((e) => e.task === "E2E"));
  });

  await step("fenêtre fermée : Kleaner reste avec une tâche active, la 2e ouverture la remontre", async () => {
    ui.close();
    closeWindow();
    await until("fenêtre pas fermée", () => fetch(`http://127.0.0.1:${PORT}/json/list`).then(() => false, () => true));
    await sleep(2000);
    assert(running(), "Kleaner s'est fermé");
    spawn(exe, [], { env, stdio: "ignore" });
    ui = await connect();
    await sees("button", "", 30_000);
  });

  await step("sans tâche : fermer la fenêtre quitte Kleaner", async () => {
    await invoke("delete_task", { id });
    ui.close();
    closeWindow();
    await until("Kleaner tourne encore", () => !running());
  });
} catch (e) {
  failures++;
  console.log(`  FAIL ${e.message}`);
} finally {
  app.kill();
  if (destructive) rmSync(picture, { recursive: true, force: true });
  await sleep(1500); // WebView2 rend ses fichiers.
  try {
    rmSync(box, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
  } catch (e) {
    console.log(`bac à sable gardé : ${e.message}`);
  }
}

console.log(failures === 0 ? "\nE2E: all steps passed" : `\nE2E: ${failures} step(s) failed`);
process.exit(failures === 0 ? 0 : 1);
