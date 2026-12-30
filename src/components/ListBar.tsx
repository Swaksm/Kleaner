import type { ReactNode } from "react";
import { useT } from "../i18n/useT";

/**
 * Barre d'une liste à cocher. À gauche, l'action de la page, en couleur, et ce qui est coché ;
 * à droite, discrets : tout cocher, tout décocher, relire la liste.
 */
export function ListBar({
  action,
  count,
  detail,
  empty,
  none,
  busy,
  danger,
  onAction,
  onAll,
  allLabel,
  onNone,
  again,
  onAgain,
}: {
  action: string;
  count: number;
  /** Taille de ce qui est coché. */
  detail?: string;
  /** Rien à cocher : il ne reste que « Chercher à nouveau », et `none` une fois la liste lue. */
  empty: boolean;
  none?: string | false;
  busy?: ReactNode;
  /** Suppression définitive : en rouge, pas dans la couleur habituelle. */
  danger?: boolean;
  onAction: () => void;
  /** Absent : rien ne se coche en lot (applis préinstallées). */
  onAll?: () => void;
  allLabel?: string;
  onNone: () => void;
  again?: string;
  onAgain?: () => void;
}) {
  const { t } = useT();
  return (
    <div className="row list-bar">
      {!empty && (
        <>
          <button className={danger ? "btn btn-danger" : "btn btn-primary"} disabled={count === 0 || !!busy} onClick={onAction}>
            {action}
          </button>
          <span className={count === 0 ? "muted" : undefined}>
            {count === 0 ? t("list.hint") : t("list.ticked").replace("{n}", String(count))}
            {count > 0 && detail && (
              <>
                {" "}
                · <span className="num">{detail}</span>
              </>
            )}
          </span>
        </>
      )}
      {empty && !busy && none && <span className="muted">{none}</span>}
      {busy && (
        <span className="loading" role="status">
          <span className="spinner" aria-hidden /> {busy}
        </span>
      )}
      <span className="row list-tools">
        {!empty && (
          <>
            {onAll && (
              <button className="btn btn-small" onClick={onAll}>
                {allLabel ?? t("media.selectVisible")}
              </button>
            )}
            {count > 0 && (
              <button className="btn btn-small" onClick={onNone}>
                {t("cleanup.selectNone")}
              </button>
            )}
          </>
        )}
        {onAgain && (
          <button className="btn btn-small" disabled={!!busy} onClick={onAgain}>
            {again}
          </button>
        )}
      </span>
    </div>
  );
}
