import { useEffect, useRef } from "react";
import { useT } from "../i18n/useT";
import { onActionProgress } from "../lib/api";
import { requestStop, setProgress, useBusy } from "../lib/busy";
import { formatBytes } from "../lib/format";
import { baseName } from "../lib/sort";

/** Fenêtre d'attente au milieu, fond grisé : rien d'autre n'est cliquable tant que l'action tourne. */
export function BusyOverlay() {
  const { t, lang } = useT();
  const busy = useBusy();
  const ref = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const off = onActionProgress(setProgress);
    return () => {
      off.then((f) => f()).catch(() => {});
    };
  }, []);

  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (busy && !d.open) d.showModal();
    if (!busy && d.open) d.close();
  }, [busy]);

  const label = busy?.label ? (busy.name?.(busy.label) ?? busy.label) : "";
  const deletion = busy?.deletion;
  const filename = deletion ? baseName(deletion.path) || deletion.path : "";
  const folder = deletion?.path.slice(0, -filename.length);
  return (
    <dialog
      ref={ref}
      className="dialog busy"
      aria-busy="true"
      // Échap ne ferme pas : l'action continuerait derrière.
      onCancel={(e) => e.preventDefault()}
    >
      {busy && (
        <>
          <h2>{busy.stopping ? t("busy.stopping") : t("busy.title")}</h2>
          <div className="dialog-body">
            {busy.total > 0 ? (
              <>
                <progress max={busy.total} value={busy.done} />
                <span className="muted small num">
                  {busy.done + 1} / {busy.total} · {label}
                </span>
              </>
            ) : (
              <progress />
            )}
            {deletion && (
              <>
                <div className="busy-file" title={deletion.path}>
                  <span className="num busy-filename">{filename}</span>
                  {folder && (
                    <span className="muted small num busy-path">
                      <bdi dir="ltr">{folder}</bdi>
                    </span>
                  )}
                </div>
                <dl className="busy-metrics">
                  <div>
                    <dt className="muted small">{t("busy.deletedFiles")}</dt>
                    <dd className="num">{deletion.files.toLocaleString(lang)}</dd>
                  </div>
                  <div>
                    <dt className="muted small">{t("busy.deletedSize")}</dt>
                    <dd className="num">{formatBytes(deletion.bytes, lang)}</dd>
                  </div>
                </dl>
              </>
            )}
            <p className="muted small">{busy.onStop ? t("busy.hintStop") : t("busy.hint")}</p>
          </div>
          {busy.onStop && (
            <div className="dialog-actions">
              <button className="btn" disabled={busy.stopping} onClick={requestStop}>
                {t("busy.stop")}
              </button>
            </div>
          )}
        </>
      )}
    </dialog>
  );
}
