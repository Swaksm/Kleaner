// Essai de la version installée : installe, démarre avec Windows en admin, réinstalle par-dessus, désinstalle.
// Touche Program Files, le registre et le Planificateur : machine jetable et admin uniquement (GitHub).
// Usage : node e2e/build.mjs nsis, puis KLEANER_E2E_DESTRUCTIVE=1 node e2e/setup.mjs
import { execFileSync, spawn } from "node:child_process";
import { existsSync, readdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { assert, closeWindow, connect, done, fail, invoke, noWindow, ps, sleep, step, ui, until } from "./lib.mjs";

if (process.env.KLEANER_E2E_DESTRUCTIVE !== "1") throw new Error("machine jetable uniquement : KLEANER_E2E_DESTRUCTIVE=1");
const dir = "src-tauri/target/debug/bundle/nsis";
const setup = resolve(dir, readdirSync(dir).find((f) => f.endsWith("-setup.exe")));
const home = join(process.env.ProgramFiles, "Kleaner");
const exe = join(home, "kleaner.exe");
const journal = join(process.env.LOCALAPPDATA, "Kleaner", "journal.log");

const pid = () => Number(ps(`(Get-Process kleaner -ErrorAction SilentlyContinue | Select-Object -First 1).Id`));
const listed = () => ps(`@(Get-ItemProperty HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*, HKLM:\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\* -ErrorAction SilentlyContinue | Where-Object DisplayName -eq 'Kleaner').Count`) === "1";
const startup = () => ps(`$t = Get-ScheduledTask -TaskName Kleaner -ErrorAction SilentlyContinue; if ($t) { "$($t.Actions[0].Execute)|$($t.Actions[0].Arguments)|$($t.Principal.RunLevel)|$($t.State)" }`);
const shortcut = () => ps(`@(Get-ChildItem "$env:ProgramData\\Microsoft\\Windows\\Start Menu\\Programs", "$env:APPDATA\\Microsoft\\Windows\\Start Menu\\Programs" -Recurse -Filter Kleaner.lnk).Count`) !== "0";
const install = () => execFileSync(setup, ["/S"], { timeout: 300_000 });

try {
  await step("installation silencieuse dans Program Files", async () => {
    install();
    assert(existsSync(exe), "exe absent de Program Files");
    assert(listed(), "absent de la liste des programmes de Windows");
    assert(shortcut(), "pas de raccourci dans le menu Démarrer");
  }, true);

  await step("démarrage avec Windows : tâche admin, réduite", async () => {
    spawn(exe, [], { stdio: "ignore" });
    await connect();
    await until("page vide", () => ui.run("document.querySelectorAll('button').length > 0"));
    assert(await invoke("is_elevated"), "pas admin");
    await invoke("set_autostart", { on: true });
    assert(await invoke("autostart_enabled"), "pas activé");
    const [run, args, level] = startup().split("|");
    assert(run.toLowerCase() === exe.toLowerCase() && args === "--minimized" && level === "Highest", startup());
    closeWindow(pid());
    await until("Kleaner tourne encore", () => !pid());
    await noWindow();
  }, true);

  await step("ouverture de session : aucune fenêtre, puis le menu Démarrer la montre", async () => {
    // Ce que Windows fait à l'ouverture de session.
    ps("Start-ScheduledTask -TaskName Kleaner");
    const id = await until("la tâche n'a pas lancé Kleaner", pid, 30_000);
    await sleep(8000);
    assert(pid() === id, "Kleaner s'est fermé tout seul");
    await noWindow();
    spawn(exe, [], { stdio: "ignore" });
    await connect();
    assert(await invoke("is_elevated"), "pas admin");
    closeWindow(id);
    await noWindow();
    await sleep(2000);
    assert(pid() === id, "fermer la fenêtre a quitté Kleaner au lieu de le laisser près de l'horloge");
  });

  await step("réinstallation par-dessus : réglage et Journal gardés", async () => {
    install();
    assert(existsSync(exe) && listed(), "installation abîmée");
    assert(startup().includes("--minimized"), "la tâche de démarrage a disparu");
    assert(existsSync(journal), "le Journal a disparu");
  });

  await step("désinstallation : programme, raccourci et tâche de démarrage retirés", async () => {
    execFileSync(join(home, "uninstall.exe"), ["/S"]);
    await until("exe encore là", () => !existsSync(exe), 60_000);
    await until("encore dans la liste des programmes", () => !listed(), 60_000);
    await until("tâche de démarrage encore là", () => !startup(), 60_000);
    assert(!shortcut(), "raccourci encore là");
    assert(!existsSync(home), `reste dans Program Files : ${existsSync(home) && readdirSync(home)}`);
  });
} catch (e) {
  fail(e);
}
done();
