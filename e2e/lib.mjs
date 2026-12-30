// Commun aux essais de bout en bout : port DevTools, page de Kleaner, étapes.
import { execFileSync } from "node:child_process";

export const PORT = 9445;
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export let ui;
let failures = 0;
export const step = async (name, fn, required) => {
  const t = Date.now();
  try {
    await fn();
    console.log(`  ok   ${name} (${Date.now() - t} ms)`);
  } catch (e) {
    failures++;
    console.log(`  FAIL ${name}: ${e.message}`);
    // Ce que l'utilisateur voyait à ce moment-là.
    console.log(`       ${await ui?.run("document.body.innerText.slice(0, 600).replace(/\\s*\\n\\s*/g, ' | ')").catch((x) => x.message)}`);
    if (required) throw new Error("la suite n'a pas de sens : arrêt");
  }
};
export const assert = (cond, msg) => {
  if (!cond) throw new Error(msg);
};
export async function until(what, fn, timeout = 15_000) {
  const end = Date.now() + timeout;
  for (;;) {
    const v = await fn();
    if (v) return v;
    if (Date.now() > end) throw new Error(`${what} (rien après ${timeout / 1000} s)`);
    await sleep(100);
  }
}

/** La page de Kleaner, dans `ui` : `run` évalue du JavaScript, `mouse` envoie un vrai clic. */
export async function connect() {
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
  // Fenêtre fermée ou plantée : les questions en attente échouent, au lieu d'attendre pour toujours.
  ws.onclose = () => waiting.forEach((f) => f({ error: { message: "fenêtre fermée" } }));
  const send = (method, params) =>
    new Promise((ok, ko) => {
      if (ws.readyState !== WebSocket.OPEN) return ko(new Error("fenêtre fermée"));
      waiting.set(++id, (d) => (d.error ? ko(new Error(d.error.message)) : ok(d.result)));
      ws.send(JSON.stringify({ id, method, params }));
    });
  ui = {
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
  // La fenêtre existe avant sa page : interroger ou cliquer trop tôt se perd.
  await until("page de Kleaner vide", () => ui.run(`!!window.__TAURI_INTERNALS__ && document.readyState === "complete" && document.querySelectorAll("button").length > 0`).catch(() => false), 60_000);
}
/** Une commande Rust, comme l'interface l'appelle. */
export const invoke = (cmd, args = {}) => ui.run(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`);
/** Plus aucune fenêtre : le port DevTools se ferme avec la dernière. */
export const noWindow = () => until("fenêtre pas fermée", () => fetch(`http://127.0.0.1:${PORT}/json/list`).then(() => false, () => true), 30_000);

// Modules de Windows seulement : ceux de PowerShell 7, hérités quand il lance ce script, cassent Windows PowerShell.
export const ps = (c) => execFileSync("powershell", ["-NoProfile", "-Command", `$env:PSModulePath="$PSHOME\\Modules"; ${c}; exit 0`], { encoding: "utf8" }).trim();
export const closeWindow = (pid) => (ui.close(), ps(`(Get-Process -Id ${pid}).CloseMainWindow()`));

export function done() {
  console.log(failures === 0 ? "\nE2E: all steps passed" : `\nE2E: ${failures} step(s) failed`);
  process.exit(failures === 0 ? 0 : 1);
}
export function fail(e) {
  failures++;
  console.log(`  FAIL ${e.message}`);
}
