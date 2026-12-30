// Test de bout en bout : pilote le vrai kleaner.exe par le port DevTools de WebView2, sans pilote ni dépendance.
// Usage : npm run e2e:build puis npm run e2e
// Données de Kleaner et fichiers temporaires dans un bac à sable : ni les réglages ni le Temp du PC ne sont touchés.
// KLEANER_E2E_DESTRUCTIVE=1 : lance aussi un vrai nettoyage et crée une photo de test (machine jetable uniquement).
import { spawn } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { assert, closeWindow, connect, done, fail, invoke, noWindow, ps, sleep, step, ui, until } from "./lib.mjs";

const exe = resolve(process.argv[2] ?? "src-tauri/target/debug/kleaner.exe");
const destructive = process.env.KLEANER_E2E_DESTRUCTIVE === "1";
const box = mkdtempSync(join(tmpdir(), "kleaner-e2e-"));
const temp = join(box, "Temp");
mkdirSync(temp);
const env = { ...process.env, LOCALAPPDATA: box, TEMP: temp, TMP: temp, WEBVIEW2_USER_DATA_FOLDER: join(box, "webview") };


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

const running = () => app.exitCode === null;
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

const launch = () => spawn(exe, [], { env, stdio: "ignore" });
let app = launch();
try {
  await connect();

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
    await until("pas de résultat", () => ui.run(`${find("details.fold summary", "Leftovers")}.some((e) => /\\d found|Nothing to do/.test(e.textContent))`), 900_000);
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

  await step("tâche : appli encore ouverte, passage sauté et rien de fermé", async () => {
    const cache = join(box, "Vivaldi", "User Data", "Default", "Cache");
    mkdirSync(cache, { recursive: true });
    const kept = tempFile(join("..", "Vivaldi", "User Data", "Default", "Cache", "data_1"), 40);
    const vivaldi = spawn(join(box, "vivaldi.exe"), ["-n", "30", "127.0.0.1"], { stdio: "ignore" });
    const other = await invoke("save_task", { task: { ...task, name: "Vivaldi", clean: ["browser-vivaldi"] }, enabled: false });
    const last = await invoke("run_task", { id: other });
    assert(last.result === "skipped" && /^close:.*vivaldi/i.test(last.detail), JSON.stringify(last));
    assert(vivaldi.exitCode === null && existsSync(kept), "appli fermée ou cache supprimé");
    vivaldi.kill();
    await invoke("delete_task", { id: other });
  });

  await step("bouton Importer : fenêtre « Ouvrir » de Windows, puis aperçu du fichier choisi", async () => {
    const file = join(box, "picked.kleaner.json");
    writeFileSync(file, JSON.stringify({ kleaner: 1, tasks: [{ ...task, name: "Picked" }] }));
    await nav("auto");
    await click(".content button", "Import");
    // Nom du fichier (champ 1148) écrit dans la fenêtre, puis « Ouvrir » (bouton 1).
    const seen = ps(`Add-Type -Namespace E2E -Name Win -MemberDefinition '
      [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
      [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
      [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
      [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
      [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, int msg, IntPtr w, string l);
      [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, int msg, IntPtr w, IntPtr l);';
      foreach ($try in 1..100) {
        $h = [IntPtr]::Zero;
        while (($h = [E2E.Win]::FindWindowEx([IntPtr]::Zero, $h, '#32770', [NullString]::Value)) -ne [IntPtr]::Zero) {
          $owner = 0; [void][E2E.Win]::GetWindowThreadProcessId($h, [ref]$owner);
          if ($owner -eq ${app.pid} -and [E2E.Win]::IsWindowVisible($h) -and [E2E.Win]::GetDlgItem($h, 1148) -ne [IntPtr]::Zero) {
            Start-Sleep -Milliseconds 500;
            [void][E2E.Win]::SendMessage([E2E.Win]::GetDlgItem($h, 1148), 12, [IntPtr]::Zero, '${file}');
            [void][E2E.Win]::PostMessage($h, 273, [IntPtr]1, [IntPtr]::Zero); 'ouverte'; exit 0
          }
        }
        Start-Sleep -Milliseconds 200
      }`);
    assert(seen === "ouverte", "la fenêtre « Ouvrir » n'est pas apparue");
    await sees("dialog[open]", "Picked");
    await click("dialog[open] button", "Cancel");
    assert((await invoke("list_tasks")).tasks.length === 1, "une tâche a été ajoutée sans confirmation");
  });

  await step("tâches importées : désactivées, interdits écartés", async () => {
    const shared = { ...task, name: "Importée", clean: ["user-temp", "windows-old"] };
    assert((await invoke("import_tasks", { text: JSON.stringify({ kleaner: 1, tasks: [shared] }), choices: ["add"] })) === 1, "pas importée");
    const t = (await invoke("list_tasks")).tasks.find((x) => x.task.name === "Importée");
    assert(t && !t.enabled && t.task.clean.join() === "user-temp", JSON.stringify(t));
    await invoke("delete_task", { id: t.id });
  });

  if (destructive) {
    await step("tâche : repoussée pendant un plein écran", async () => {
      const kept = tempFile("game.tmp", 40);
      await invoke("save_task", { id, task: { ...task, options: { ...options, skipDuringGame: true } }, enabled: true });
      const state = join(box, "screen.txt");
      // Une fenêtre noire sur tout l'écran, comme un jeu ; elle écrit ce que Windows en dit (2, 3 ou 4 : plein écran).
      const game = spawn("powershell", ["-NoProfile", "-Sta", "-Command", `$env:PSModulePath="$PSHOME\\Modules"; Add-Type -AssemblyName System.Windows.Forms;
        Add-Type -Namespace E2E -Name Shell -MemberDefinition '[DllImport("shell32.dll")] public static extern int SHQueryUserNotificationState(out int s);';
        $f = New-Object Windows.Forms.Form; $f.FormBorderStyle = 'None'; $f.WindowState = 'Maximized'; $f.TopMost = $true; $f.BackColor = 'Black'; $f.Add_Shown({ $f.Activate() });
        $t = New-Object Windows.Forms.Timer; $t.Interval = 3000; $t.Add_Tick({ $s = 0; $hr = [E2E.Shell]::SHQueryUserNotificationState([ref]$s); Set-Content '${state}' "$s hr=$hr explorer=$(@(Get-Process explorer -ErrorAction SilentlyContinue).Count)" }); $t.Start();
        [Windows.Forms.Application]::Run($f)`], { stdio: "ignore" });
      await until("la fenêtre plein écran ne s'ouvre pas", () => existsSync(state), 30_000);
      await sleep(1000);
      // Compte de moins d'une heure, comme sur GitHub : Windows répond toujours 6 (« quiet time »), même en plein écran.
      const seen = Number(readFileSync(state, "utf8").split(" ")[0]);
      if (![2, 3, 4].includes(seen)) {
        game.kill();
        console.log(`  --   NON VÉRIFIÉ : Windows ne signale pas le plein écran sur cette machine (état ${seen})`);
        return;
      }
      const vivaldi = spawn(join(box, "vivaldi.exe"), ["-n", "10", "127.0.0.1"], { stdio: "ignore" });
      await new Promise((r) => vivaldi.on("exit", r));
      const last = await until("passage pas noté", async () => (await invoke("list_tasks")).tasks.find((t) => t.id === id && t.last?.detail === "game"), 30_000).finally(() => game.kill());
      assert(last.last.result === "skipped" && existsSync(kept), "le nettoyage a eu lieu pendant le plein écran");
    });

    await step("tâche : Corbeille, seulement ce qui a été jeté il y a longtemps", async () => {
      mkdirSync(picture, { recursive: true });
      const bin = `${process.env.SystemDrive}\\$Recycle.Bin`;
      // Fiche `$I…` d'un fichier jeté : date de suppression à l'octet 16, chemin d'origine à la fin.
      const record = (name) =>
        readdirSync(bin).flatMap((sid) => { try { return readdirSync(join(bin, sid)).map((f) => join(bin, sid, f)); } catch { return []; } })
          .find((f) => /\\\$I[^\\]*$/.test(f) && readFileSync(f).includes(Buffer.from(name, "utf16le")));
      for (const n of ["e2e-old.txt", "e2e-new.txt"]) {
        const f = join(picture, n);
        writeFileSync(f, n);
        ps(`Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile('${f}', 'OnlyErrorDialogs', 'SendToRecycleBin')`);
        assert(record(n), `${n} pas dans la Corbeille`);
      }
      const file = record("e2e-old.txt"), data = readFileSync(file);
      data.writeBigUInt64LE(data.readBigUInt64LE(16) - 40n * 86_400n * 10_000_000n, 16);
      ps(`(Get-Item -Force '${file}').Attributes = 'Normal'`);
      writeFileSync(file, data);
      const b = await invoke("save_task", { task: { ...task, name: "Corbeille", clean: ["recycle-bin"] }, enabled: false });
      const last = await invoke("run_task", { id: b });
      assert(!record("e2e-old.txt") && record("e2e-new.txt"), JSON.stringify(last));
      await invoke("delete_task", { id: b });
    });
  }

  await step("fenêtre fermée : Kleaner reste avec une tâche active, la 2e ouverture la remontre", async () => {
    let planned;
    if (destructive) {
      // Jour et heure fixes, sans fenêtre : dans une à deux minutes.
      const at = new Date(Date.now() + 75_000);
      const day = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"][at.getDay()];
      const time = `${String(at.getHours()).padStart(2, "0")}:${String(at.getMinutes()).padStart(2, "0")}`;
      await invoke("save_task", { id, task: { ...task, when: { type: "weekly", day, time, catchUp: true } }, enabled: true });
      planned = tempFile("planned.tmp", 40);
    }
    closeWindow(app.pid);
    await noWindow();
    await sleep(2000);
    assert(running(), "Kleaner s'est fermé");
    if (planned) await until("la tâche n'est pas passée à l'heure prévue", () => !existsSync(planned), 120_000);
    spawn(exe, [], { env, stdio: "ignore" });
    await connect();
    await sees("button", "", 30_000);
  });

  await step("PC éteint à l'heure prévue : rattrapage au lancement suivant", async () => {
    await invoke("save_task", { id, task: { ...task, when: { type: "weekly", day: "sunday", time: "20:00", catchUp: true } }, enabled: true });
    ui.close();
    app.kill(); // Net, comme une coupure de courant.
    await noWindow();
    const file = join(box, "Kleaner", "tasks.json");
    const saved = JSON.parse(readFileSync(file, "utf8"));
    saved.tasks.find((t) => t.id === id).state.since -= 8 * 86_400;
    writeFileSync(file, JSON.stringify(saved));
    const missed = tempFile("missed.tmp", 40);
    app = launch();
    await connect();
    await until("pas de rattrapage", () => !existsSync(missed), 60_000);
  });

  await step("sans tâche : fermer la fenêtre quitte Kleaner", async () => {
    await sees("button", "", 30_000);
    await invoke("delete_task", { id });
    closeWindow(app.pid);
    await until("Kleaner tourne encore", () => !running());
    await noWindow();
  });

  await step("quitter pendant un nettoyage : arrêt rapide, Journal exact", async () => {
    const total = 20_000, many = join(temp, "many"), t = Date.now() / 1000 - 40 * 86_400;
    mkdirSync(many);
    for (let i = 0; i < total; i++) {
      writeFileSync(join(many, `${i}.tmp`), "x");
      utimesSync(join(many, `${i}.tmp`), t, t);
    }
    const left = () => (existsSync(many) ? readdirSync(many).length : 0);
    app = launch();
    await connect();
    await sees("button", "", 30_000);
    await ui.run(`void window.__TAURI_INTERNALS__.invoke("run_cleaners", { ids: ["user-temp"] })`);
    await until("nettoyage pas commencé", () => left() < total);
    closeWindow(app.pid);
    await until("Kleaner tourne encore", () => !running());
    const kept = left();
    const line = readFileSync(join(box, "Kleaner", "journal.log"), "utf8").trim().split("\n").map((l) => JSON.parse(l)).at(-1);
    assert(kept > 0, "nettoyage fini avant la fermeture : rien n'est prouvé");
    assert(line.action === "clean:user-temp" && Math.abs(line.files - (total - kept)) <= 5, `${total - kept} supprimés, Journal : ${JSON.stringify(line)}`);
  });
} catch (e) {
  fail(e);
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

done();
