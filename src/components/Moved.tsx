import { useEffect, useRef } from "react";
import { useT, type Key } from "../i18n/useT";
import { TABS, type Page } from "../lib/nav";

const STORAGE_KEY = "movedSeen";

/** Premier lancement après la mise à jour vers la 2.0 (jamais pour une nouvelle installation : l'assistant le marque vu). */
export function isMovedPending(): boolean {
  try {
    return localStorage.getItem(STORAGE_KEY) === null;
  } catch {
    return false;
  }
}

export function markMovedSeen() {
  try {
    localStorage.setItem(STORAGE_KEY, "1");
  } catch {}
}

/** « Ce qui a bougé » : où sont passées les pages de la version 1. Relançable depuis les Paramètres. */
export function Moved({ onClose, go }: { onClose: () => void; go: (page: Page) => void }) {
  const { t } = useT();
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => ref.current?.showModal(), []);

  function close() {
    markMovedSeen();
    onClose();
  }

  const names = (pages: readonly Page[]) => pages.map((p) => t(`nav.${p}` as Key)).join(", ");
  const rows: [string, string, Page][] = [
    [t("nav.analyse"), t("moved.scan"), "home"],
    [names(TABS.files.slice(1)), t("nav.files"), "analyse"],
    [names(TABS.cleanup.slice(1)), t("nav.cleanup"), "duplicates"],
    [names(TABS.pc), t("nav.pc"), "programs"],
    [t("nav.about"), t("nav.settings"), "settings"],
  ];

  return (
    <dialog ref={ref} className="dialog" aria-labelledby="moved-title" onCancel={close}>
      <h2 id="moved-title">{t("moved.title")}</h2>
      <div className="dialog-body">
        <p>{t("moved.intro")}</p>
        <ul className="recs">
          {rows.map(([from, to, page]) => (
            <li key={page}>
              <div>
                {from}
                <p className="muted small">→ {to}</p>
              </div>
              <button
                className="btn btn-small"
                onClick={() => {
                  close();
                  go(page);
                }}
              >
                {t("analyse.open")}
              </button>
            </li>
          ))}
        </ul>
        <p className="muted small">{t("moved.search")}</p>
      </div>
      <div className="dialog-actions">
        <button className="btn btn-primary" autoFocus onClick={close}>
          {t("moved.ok")}
        </button>
      </div>
    </dialog>
  );
}
