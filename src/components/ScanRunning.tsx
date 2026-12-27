import { useT } from "../i18n/useT";
import { cancelScan } from "../lib/api";
import { formatBytes } from "../lib/format";
import type { Scan } from "../lib/useScan";
import { Card } from "./Card";

/** Analyse en cours : fichiers vus, taille, Arrêter. `progress` : pas de total connu d'avance, donc pas de pourcentage. */
export function ScanRunning({ progress }: { progress: NonNullable<Scan["progress"]> }) {
  const { t, lang } = useT();
  return (
    <Card>
      <div role="status">
        <strong>{t("analyse.running")}</strong>
      </div>
      <progress className="scan-progress" aria-label={t("analyse.running")} />
      <div className="row stats">
        <span>
          <span className="num big">{progress.files.toLocaleString(lang)}</span> {t("analyse.files")}
        </span>
        <span className="num big">{formatBytes(progress.bytes, lang)}</span>
        <span className="muted">{Math.round((Date.now() - progress.start) / 1000)} s</span>
      </div>
      <button className="btn" onClick={() => cancelScan()}>
        {t("busy.stop")}
      </button>
    </Card>
  );
}
