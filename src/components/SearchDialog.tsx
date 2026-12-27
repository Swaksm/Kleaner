import { useEffect, useRef, useState } from "react";
import { useT } from "../i18n/useT";
import { match } from "../lib/nav";
import { outside } from "./MediaViewer";

/** Ctrl+K : une page ou une action par son nom. Flèches pour choisir, Entrée pour ouvrir, Échap pour fermer. */
export function SearchDialog({ entries, onClose }: { entries: { label: string; run: () => void }[]; onClose: () => void }) {
  const { t } = useT();
  const ref = useRef<HTMLDialogElement>(null);
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  const hits = match(entries, query);

  useEffect(() => ref.current?.showModal(), []);
  useEffect(() => {
    ref.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
  }, [at, query]);

  function open(i: number) {
    if (!hits[i]) return;
    onClose();
    hits[i].run();
  }

  return (
    <dialog ref={ref} className="dialog palette" aria-label={t("search.label")} onCancel={onClose} onClick={(e) => outside(e, ref.current) && onClose()}>
      <input
        className="search"
        type="search"
        autoFocus
        role="combobox"
        aria-expanded="true"
        aria-controls="palette-list"
        aria-activedescendant={hits[at] ? `palette-${at}` : undefined}
        aria-label={t("search.label")}
        placeholder={t("search.label")}
        value={query}
        onChange={(e) => {
          setQuery(e.target.value);
          setAt(0);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            setAt((at + (e.key === "ArrowDown" ? 1 : hits.length - 1)) % Math.max(1, hits.length));
          } else if (e.key === "Enter") {
            e.preventDefault();
            open(at);
          }
        }}
      />
      <ul id="palette-list" role="listbox" className="palette-list">
        {hits.map((h, i) => (
          <li key={h.label} id={`palette-${i}`} role="option" aria-selected={i === at} onMouseMove={() => setAt(i)} onClick={() => open(i)}>
            {h.label}
          </li>
        ))}
        {hits.length === 0 && <li className="muted">{t("search.none")}</li>}
      </ul>
    </dialog>
  );
}
