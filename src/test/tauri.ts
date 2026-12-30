// Remplace @tauri-apps/api/core dans les tests : les réponses fictives de la démo, chaque appel noté, une réponse changée au besoin.

export const calls: { cmd: string; args: Record<string, unknown> }[] = [];
let answers: Record<string, (args: Record<string, unknown>) => unknown> = {};

/** Réponse d'une commande Rust pour ce test ; lever une erreur (texte) simule un refus. */
export function answer(cmd: string, fn: (args: Record<string, unknown>) => unknown) {
  answers[cmd] = fn;
}
export function resetTauri() {
  calls.length = 0;
  answers = {};
}
/** Arguments de chaque appel d'une commande. */
export const sent = (cmd: string) => calls.filter((c) => c.cmd === cmd).map((c) => c.args);

export const convertFileSrc = (path: string) => path;
export async function invoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  calls.push({ cmd, args });
  if (answers[cmd]) return answers[cmd](args) as T;
  // Chargée au premier appel : la démo lit l'adresse de la page, absente des tests sans page.
  return (await import("../demo/core")).invoke<T>(cmd, args);
}
