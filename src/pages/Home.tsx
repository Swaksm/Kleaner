import { useEffect, useState } from "react";
import type { Go, Hint } from "../App";
import { Card } from "../components/Card";
import { DrivePicker } from "../components/DrivePicker";
import { ScanRunning } from "../components/ScanRunning";
import { SizeBar } from "../components/SizeBar";
import { StatusPill } from "../components/StatusPill";
import { useT, type Key } from "../i18n/useT";
import { findLeftovers, freedTotal, onedriveRoots } from "../lib/api";
import { useDiskVersion } from "../lib/busy";
import { formatBytes } from "../lib/format";
import type { Page } from "../lib/nav";
import { useScanResult } from "../lib/scanStore";
import { inTime, lastText, useTasks, whenText } from "../lib/tasks";
import { useRecoverable } from "../lib/useRecoverable";
import type { Scan } from "../lib/useScan";

const MONTH = 30 * 86_400;

/** Accueil : une action principale (analyser, puis nettoyer sans risque), le reste en liste. */
export function Home({ scan: scanner, onScan, go }: { scan: Scan; onScan: () => void; go: Go }) {
  const { t, lang } = useT();
  const scan = useScanResult();
  const recoverable = useRecoverable(scan);
  const [leftovers, setLeftovers] = useState<number | null>(null);
  const [onedrive, setOnedrive] = useState(false);
  // Espace libéré par Kleaner depuis le début, lu dans le journal (rien de nouveau n'est enregistré).
  const [gained, setGained] = useState<[number, number] | null>(null);
  const disk = useDiskVersion();
  const drives = scanner.drives.filter((d) => d.kind === "fixed");

  useEffect(() => {
    onedriveRoots().then((r) => setOnedrive(r.length > 0), () => {});
  }, []);

  // Après chaque nettoyage ou mise à la Corbeille, l'espace gagné se relit.
  useEffect(() => {
    freedTotal().then(setGained, () => {});
  }, [disk]);

  useEffect(() => {
    if (!scan) return;
    findLeftovers().then((l) => setLeftovers(l.filter((x) => x.trashable).reduce((s, x) => s + x.size, 0)), () => {});
  }, [scan?.duration_ms, disk]);

  const oldProjects = scan?.artifacts.filter((a) => a.project_modified < Date.now() / 1000 - 3 * MONTH).reduce((s, a) => s + a.size, 0) ?? 0;

  // Le reste, de la plus grosse prise connue à la plus personnelle ; masqué si rien à gagner. `null` : taille pas encore connue.
  const recs: { key: Key; detail: Key; size: number | null; page: Page; hint?: Hint }[] = [
    { key: "home.rec.bigFiles", detail: "home.rec.bigFilesDetail", size: null, page: "analyse" },
    { key: "home.rec.duplicates", detail: "home.rec.duplicatesDetail", size: null, page: "duplicates" },
    { key: "home.rec.leftovers", detail: "home.rec.leftoversDetail", size: leftovers ?? 0, page: "programs", hint: "leftovers" },
    { key: "home.rec.projects", detail: "home.rec.projectsDetail", size: oldProjects, page: "projects" },
    ...(onedrive ? [{ key: "home.rec.onedrive" as Key, detail: "home.rec.onedriveDetail" as Key, size: null, page: "onedrive" as Page }] : []),
  ];

  return (
    <>
      {gained && gained[0] > 0 && (
        <p className="gained">
          {t("home.gained")
            .replace("{size}", formatBytes(gained[0], lang))
            .replace("{date}", new Date(gained[1] * 1000).toLocaleDateString(lang, { day: "numeric", month: "long", year: "numeric" }))}
        </p>
      )}

      {scanner.progress ? (
        <ScanRunning progress={scanner.progress} />
      ) : !scan ? (
        <div className="card hero" data-tour="scan">
          <p>{t("home.intro")}</p>
          <button className="btn btn-primary btn-big" disabled={!scanner.canStart} onClick={onScan}>
            {t("home.scan")}
          </button>
        </div>
      ) : (
        <div className="card hero" data-tour="scan">
          {recoverable === null ? (
            <span className="loading" role="status">
              <span className="spinner" aria-hidden /> {t("cleanup.estimating")}
            </span>
          ) : recoverable > 0 ? (
            <div>
              <div className="done-big num">{formatBytes(recoverable, lang)}</div>
              <p>{t("home.safe")}</p>
            </div>
          ) : (
            <strong>{t("cleanup.nothingLeft")}</strong>
          )}
          <div className="row">
            {!!recoverable && (
              <button className="btn btn-primary btn-big" onClick={() => go("cleanup", "safe")}>
                {t("home.quickClean")}
              </button>
            )}
            <button className="link" disabled={!scanner.canStart} onClick={onScan}>
              {t("analyse.restart")}
            </button>
          </div>
          {scan.cancelled && <StatusPill status="warn">{t("analyse.cancelled")}</StatusPill>}
        </div>
      )}
      {scanner.error && <StatusPill status="danger">{scanner.error}</StatusPill>}

      {scan && !scanner.progress && (
        <Card title={t("home.also")}>
          <ul className="recs">
            {recs
              .filter((r) => r.size === null || r.size > 0)
              .map((r) => (
                <li key={r.key}>
                  <div>
                    <strong>{t(r.key)}</strong>
                    <p className="muted small">{t(r.detail)}</p>
                  </div>
                  {r.size !== null && <span className="num big">{formatBytes(r.size, lang)}</span>}
                  <button className="btn" aria-label={`${t("home.see")} : ${t(r.key)}`} onClick={() => go(r.page, r.hint)}>
                    {t("home.see")}
                  </button>
                </li>
              ))}
          </ul>
        </Card>
      )}

      <Card title={t("home.drives")}>
        {drives.map((d) => (
          <SizeBar
            key={d.root}
            label={`${d.root} · ${formatBytes(d.free, lang)} ${t("analyse.freeOf")} ${formatBytes(d.total, lang)}`}
            value={`${Math.round(((d.total - d.free) / Math.max(1, d.total)) * 100)} % ${t("analyse.used")}`}
            ratio={(d.total - d.free) / Math.max(1, d.total)}
            usage
          />
        ))}
        {scanner.drives.length > 1 && (
          <details className="drives-again">
            <summary className="muted">{t("drives.change")}</summary>
            <DrivePicker drives={scanner.drives} selected={scanner.roots} onChange={scanner.setRoots} />
          </details>
        )}
      </Card>

      <AutomationCard go={go} />
    </>
  );
}

/** Prochaine tâche et dernier résultat, ou l'invitation à partir d'un modèle. */
function AutomationCard({ go }: { go: Go }) {
  const { t, lang } = useT();
  const view = useTasks();
  if (!view) return null;
  const on = view.tasks.filter((x) => x.enabled);
  // Une tâche « quand une appli se ferme » n'a pas d'heure : montrée seulement s'il n'y a rien d'autre.
  const next = [...on].sort((a, b) => (a.nextRun ?? Infinity) - (b.nextRun ?? Infinity))[0];
  const last = view.tasks.filter((x) => x.last).sort((a, b) => b.last!.ts - a.last!.ts)[0];
  return (
    <Card title={t("nav.auto")}>
      {view.tasks.length === 0 ? (
        <>
          <p className="muted">{t("auto.none")}</p>
          <button className="btn" onClick={() => go("auto")}>
            {t("auto.seeTemplates")}
          </button>
        </>
      ) : (
        <ul className="recs">
          <li>
            <div>
              <strong>{next ? `${t("auto.next")} ${next.task.name}` : t("auto.noneOn")}</strong>
              {next && (
                <p className="muted small">
                  {view.paused ? t("auto.paused") : `${whenText(next.task.when, t, lang)}${next.nextRun ? ` · ${inTime(next.nextRun, lang)}` : ""}`}
                </p>
              )}
            </div>
            <button className="btn" aria-label={`${t("home.see")} : ${t("nav.auto")}`} onClick={() => go("auto")}>
              {t("home.see")}
            </button>
          </li>
          {last && (
            <li>
              <div>
                <strong>{last.task.name}</strong>
                <p className="muted small">{lastText(last.last, t, lang)}</p>
              </div>
              <button className="btn" aria-label={`${t("home.see")} : ${t("nav.journal")}`} onClick={() => go("journal", "tasks")}>
                {t("home.see")}
              </button>
            </li>
          )}
        </ul>
      )}
    </Card>
  );
}
