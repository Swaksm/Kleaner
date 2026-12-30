import { baseName } from "../lib/sort";
import type { ReactNode } from "react";

/**
 * Nom en gras, chemin complet dessous : on reconnaît l'élément avant de lire où il est.
 * `at` : chemin montré quand il diffère (projet de code : son nom, puis le dossier à supprimer).
 */
export function FileName({ path, at = path, note, children }: { path: string; at?: string; note?: string; children?: ReactNode }) {
  return (
    <span className="file">
      <strong>
        {baseName(path)}
        {note && <span className="muted small"> · {note}</span>}
      </strong>
      <span className="muted path small">{at}</span>
      {children}
    </span>
  );
}
