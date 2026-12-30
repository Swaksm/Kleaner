import { useEffect, useState } from "react";
import type { Go } from "../App";
import { Card } from "../components/Card";
import { Intro } from "../components/Intro";
import { CleanerCard } from "../components/CleanerCard";
import { CleanupPreview } from "../components/CleanupPreview";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { SizeBar } from "../components/SizeBar";
import { Skeleton } from "../components/Skeleton";
import { StatusPill } from "../components/StatusPill";
import { useT, type Key } from "../i18n/useT";
import {
  createRestorePoint,
  type RestorePoint,
  estimateCleaners,
  listCleaners,
  listDrives,
  type DriveInfo,
  runCleaners,
  type CleanReport,
  type Cleaner,
  type CleanersView,
} from "../lib/api";
import { formatBytes } from "../lib/format";
import { forgetRecoverable } from "../lib/useRecoverable";

const GROUPS = ["windows", "browsers", "apps", "dev", "community", "system"] as const;

/** `quick` : venu du bouton « Nettoyer sans risque » de l'Accueil, coche les éléments sans risque ; l'utilisateur les voit et clique lui-même sur « Nettoyer la sélection ». */
export function Cleanup({ quick, onQuickDone, go, onAutomate }: { quick: boolean; onQuickDone: () => void; go: Go; onAutomate: (ids: string[]) => void }) {
  const { t, lang, tx } = useT();
  const [view, setView] = useState<CleanersView | null>(null);
  const [estimates, setEstimates] = useState<Map<string, CleanReport> | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [confirm, setConfirm] = useState(false);
  const [preview, setPreview] = useState(false);
  const [heavy, setHeavy] = useState<Cleaner | null>(null);
  const [heavyAck, setHeavyAck] = useState(false);
  // Point de restauration avant un nettoyage lourd : coché par défaut.
  const [restoreFirst, setRestoreFirst] = useState(true);
  const [restoring, setRestoring] = useState(false);
  const [restore, setRestore] = useState<RestorePoint | null>(null);
  // Point impossible : on demande avant de lancer le nettoyage lourd.
  const [noRestore, setNoRestore] = useState<{ id: string; detail: string } | null>(null);
  const [running, setRunning] = useState(false);
  // `asked` : nettoyages demandés ; il en manque dans `list` si l'utilisateur a cliqué sur Arrêter.
  const [results, setResults] = useState<{ asked: number; list: CleanReport[] } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showEmpty, setShowEmpty] = useState(false);
  const [program, setProgram] = useState("");
  // Espace libre des disques avant / après le dernier nettoyage (écran de fin).
  const [drives, setDrives] = useState<{ before: DriveInfo[]; after: DriveInfo[] } | null>(null);

  /** Quelque chose à gagner, rien qui bloque. */
  const usable = (id: string, map: Map<string, CleanReport>) => (map.get(id)?.bytes ?? 0) > 0 && map.get(id)!.blocked_by.length === 0;
  // Sans risque : le catalogue communautaire et ce qui demande un avis ne sont jamais cochés en bloc.
  const selectable = (c: Cleaner, map: Map<string, CleanReport>) => c.level === "safe" && c.group !== "community" && !c.ask && usable(c.id, map);

  // Jamais de sélection automatique : l'utilisateur coche lui-même, ou clique « Cocher les éléments sans risque »
  // (ici ou sur l'Accueil). La confirmation montre toujours la liste avant toute suppression.
  async function load() {
    setEstimates(null);
    try {
      const v = await listCleaners();
      setView(v);
      const list = await estimateCleaners();
      const map = new Map(list.map((r) => [r.id, r]));
      setEstimates(map);
      // On garde la sélection de l'utilisateur, sauf ce qui est devenu vide ou bloqué.
      setSelected((prev) => new Set([...prev].filter((id) => usable(id, map))));
    } catch (e) {
      setError(String(e));
    }
  }

  function selectSafe() {
    if (!view || !estimates) return;
    setSelected(new Set(view.cleaners.filter((c) => selectable(c, estimates)).map((c) => c.id)));
  }

  useEffect(() => {
    load();
  }, []);

  useEffect(() => {
    if (!quick || !view || !estimates) return;
    const ids = view.cleaners.filter((c) => selectable(c, estimates)).map((c) => c.id);
    setSelected(new Set(ids));
    onQuickDone();
  }, [quick, view, estimates]);

  function lockReason(c: Cleaner): string | undefined {
    if (c.admin && !view?.elevated) return t("cleanup.needsAdmin");
    const r = estimates?.get(c.id);
    if (r && r.blocked_by.length > 0) return `${t("cleanup.closeFirst")} ${r.blocked_by.join(", ")}`;
    return undefined;
  }

  function toggle(id: string) {
    const next = new Set(selected);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setSelected(next);
  }

  async function run(ids: string[]) {
    setConfirm(false);
    setHeavy(null);
    setHeavyAck(false);
    setRunning(true);
    setError(null);
    try {
      const fixed = () => listDrives().then((d) => d.filter((x) => x.kind === "fixed"), () => [] as DriveInfo[]);
      const before = await fixed();
      const list = await runCleaners(ids, (id) => {
        const c = view?.cleaners.find((x) => x.id === id);
        return c ? tx(c.label) : id;
      });
      setResults({ asked: ids.length, list });
      forgetRecoverable();
      setDrives({ before, after: await fixed() });
      setSelected(new Set());
      await load();
    } catch (e) {
      setError(String(e));
    } finally {
      setRunning(false);
    }
  }

  async function runHeavy(id: string) {
    setRestore(null);
    if (!restoreFirst) return run([id]);
    setHeavy(null);
    setHeavyAck(false);
    setRestoring(true);
    const point = await createRestorePoint().catch((e): RestorePoint => ({ status: "failed", detail: String(e) }));
    setRestoring(false);
    setRestore(point);
    if (point.status === "failed") setNoRestore({ id, detail: point.detail });
    else await run([id]);
  }

  if (!view) return error ? <StatusPill status="danger">{error}</StatusPill> : <Skeleton lines={6} />;

  const byId = new Map(view.cleaners.map((c) => [c.id, c]));
  const chosen = [...selected].map((id) => byId.get(id)!).filter(Boolean);
  const chosenBytes = chosen.reduce((s, c) => s + (estimates?.get(c.id)?.bytes ?? 0), 0);
  const safe = estimates ? view.cleaners.filter((c) => selectable(c, estimates)) : [];
  const safeBytes = safe.reduce((s, c) => s + (estimates?.get(c.id)?.bytes ?? 0), 0);

  if (results) {
    const freed = results.list.reduce((s, r) => s + r.bytes, 0);
    const skipped = results.list.reduce((s, r) => s + r.skipped, 0);
    const missed = results.asked - results.list.length;
    return (
      <>
        <div className="card done-card" role="status">
          <div className="done-head">
            <svg className="done-check" viewBox="0 0 24 24" width="40" height="40" aria-hidden fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
              <path d="M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0z" />
              <path d="m8 12 3 3 5-6" />
            </svg>
            <div>
              <div className="done-big num">{formatBytes(freed, lang)}</div>
              <div className="muted">{t("cleanup.freed")}</div>
            </div>
          </div>
          {drives?.after
            .map((d) => ({ d, b: drives.before.find((x) => x.root === d.root) }))
            .filter(({ d, b }) => b && d.free !== b.free)
            .map(({ d, b }) => (
              <SizeBar
                key={d.root}
                label={`${d.root} · ${formatBytes(b!.free, lang)} → ${formatBytes(d.free, lang)} ${t("cleanup.freeSpace")}`}
                value={`${Math.round(((d.total - d.free) / Math.max(1, d.total)) * 100)} % ${t("analyse.used")}`}
                ratio={(d.total - d.free) / Math.max(1, d.total)}
                usage
              />
            ))}
        </div>
        {error && <StatusPill status="danger">{error}</StatusPill>}
        <Card title={t("cleanup.results")}>
          <ul className="recs">
            {missed > 0 && (
              <li>
                <div>
                  <strong>{t("cleanup.stopped")}</strong>
                  <p className="muted small">{t("cleanup.stoppedDetail").replace("{n}", String(missed))}</p>
                </div>
              </li>
            )}
            {skipped > 0 && (
              <li>
                <div>
                  <strong>
                    {t("cleanup.skipped").replace("{n}", skipped.toLocaleString(lang))}
                  </strong>
                  <p className="muted small">{t("cleanup.skippedWhy")}</p>
                </div>
              </li>
            )}
            <li>
              <strong>{t("cleanup.logged")}</strong>
              <button className="btn" aria-label={`${t("home.see")} : ${t("nav.journal")}`} onClick={() => go("journal")}>
                {t("home.see")}
              </button>
            </li>
          </ul>
          <ul className="items">
            {results.list.map((r) => (
              <li key={r.id}>
                <span>{byId.has(r.id) ? tx(byId.get(r.id)!.label) : r.id}</span>
                <span className="num">{formatBytes(r.bytes, lang)}</span>
                <span>
                  {r.error ? (
                    <StatusPill status="danger">{r.error}</StatusPill>
                  ) : r.skipped > 0 ? (
                    <StatusPill status="warn">
                      {r.skipped} {t("journal.skipped")}
                    </StatusPill>
                  ) : (
                    <StatusPill status="ok">{t("journal.done")}</StatusPill>
                  )}
                </span>
              </li>
            ))}
          </ul>
          {restore && restore.status !== "failed" && (
            <StatusPill status="ok">
              {restore.status === "created"
                ? t("cleanup.restoreCreated")
                : `${t("cleanup.restoreRecent")} ${new Date(restore.ts * 1000).toLocaleString(lang)}`}
            </StatusPill>
          )}
        </Card>
        <button
          className="btn btn-primary"
          onClick={() => {
            setResults(null);
            setRestore(null);
          }}
        >
          {t("cleanup.back")}
        </button>
      </>
    );
  }

  return (
    <>
      {error && <StatusPill status="danger">{error}</StatusPill>}

      {/* Reste en haut pendant le défilement : on coche plus bas, on nettoie sans remonter. */}
      <div className="cleanup-bar">
        <span className="cleanup-sum">
          {chosen.length > 0 ? (
            <>
              <strong>{chosen.length}</strong> {t("cleanup.ticked")} · <span className="num">{formatBytes(chosenBytes, lang)}</span>
            </>
          ) : !estimates ? (
            <span className="loading" role="status">
              <span className="spinner" aria-hidden /> {t("cleanup.estimating")}
            </span>
          ) : (
            <span className="muted">{t(safe.length > 0 ? "cleanup.nothing" : "cleanup.nothingLeft")}</span>
          )}
        </span>
        <div className="row">
          {chosen.length > 0 ? (
            <>
              <button className="link" disabled={running} onClick={() => setSelected(new Set())}>
                {t("cleanup.selectNone")}
              </button>
              <button className="link" disabled={running} onClick={() => setPreview(true)}>
                {t("preview.button")}
              </button>
              <button className="btn btn-primary" disabled={running} onClick={() => setConfirm(true)}>
                {t("cleanup.run")}
              </button>
            </>
          ) : (
            safe.length > 0 && (
              <button className="btn btn-primary" disabled={running} onClick={selectSafe}>
                {t("cleanup.selectSafe")} · {formatBytes(safeBytes, lang)}
              </button>
            )
          )}
        </div>
      </div>

      <p className="muted">{t("cleanup.intro")}</p>
      {!view.elevated && <p className="muted">{t("cleanup.chartAdminHint")}</p>}

      <div className="row">
        <button className="link" disabled={running || !estimates} onClick={() => onAutomate((chosen.length > 0 ? chosen : safe).map((c) => c.id))}>
          {t("cleanup.automate")}
        </button>
        <button className="link" disabled={running || !estimates} onClick={load}>
          {t("cleanup.refresh")}
        </button>
        {estimates && (
          <label className="check">
            <input type="checkbox" checked={showEmpty} onChange={(e) => setShowEmpty(e.target.checked)} />
            {t("cleanup.showEmpty")}
          </label>
        )}
      </div>

      {GROUPS.map((g) => {
        const all = view.cleaners.filter((c) => c.group === g && c.level === "safe");
        // Logiciel absent ou cache déjà vide : masqué, sauf si l'utilisateur veut tout voir.
        // Les éléments admin non estimés restent visibles (on ne sait pas encore s'ils sont vides).
        const empty = (c: Cleaner) => !!estimates && !(c.admin && !view.elevated) && (estimates.get(c.id)?.bytes ?? 0) === 0;
        const shown = showEmpty ? all : all.filter((c) => !empty(c));
        // Catalogue communautaire : long, donc trié par programme et filtrable. La sélection cachée par le filtre est gardée.
        const items =
          g === "community"
            ? shown
                .filter((c) => tx(c.label).toLowerCase().includes(program.trim().toLowerCase()))
                .sort((a, b) => tx(a.label).localeCompare(tx(b.label), lang))
            : shown;
        if (all.length === 0) return null;
        const bytes = items.reduce((n, c) => n + (estimates?.get(c.id)?.bytes ?? 0), 0);
        const ticked = items.filter((c) => selected.has(c.id)).length;
        const summary = [bytes > 0 && formatBytes(bytes, lang), ticked > 0 && `${ticked} ${t("cleanup.ticked")}`].filter(Boolean).join(" · ");
        return (
          <Card key={g} title={t(`group.${g}` as Key)} fold={{ id: `cleanup-${g}`, summary }}>
            {g === "community" && <Intro short={t("cleanup.communityShort")} more={t("cleanup.communityIntro")} />}
            {g === "community" && shown.length > 0 && (
              <input className="search" type="search" value={program} placeholder={t("programs.search")} aria-label={t("programs.search")} onChange={(e) => setProgram(e.target.value)} />
            )}
            {items.length === 0 && <p className="muted">{t(shown.length > 0 ? "filter.none" : "cleanup.nothing")}</p>}
            {items.map((c) => (
              <CleanerCard
                key={c.id}
                cleaner={c}
                report={estimates?.get(c.id)}
                locked={lockReason(c)}
                checked={selected.has(c.id)}
                onToggle={() => toggle(c.id)}
                compact={g === "community"}
              />
            ))}
          </Card>
        );
      })}

      <Card title={t("group.heavy")} fold={{ id: "cleanup-heavy" }}>
        <p className="muted">{t("cleanup.heavyIntro")}</p>
        {restoring && (
          <span className="loading" role="status">
            <span className="spinner" aria-hidden /> {t("cleanup.restoring")}
          </span>
        )}
        {view.cleaners
          .filter((c) => c.level === "heavy")
          .map((c) => (
            <CleanerCard key={c.id} cleaner={c} report={estimates?.get(c.id)} locked={lockReason(c)}>
              <button className="btn btn-danger" disabled={!!lockReason(c) || running || restoring} onClick={() => setHeavy(c)}>
                {t("cleanup.heavyRun")}
              </button>
            </CleanerCard>
          ))}
      </Card>

      {preview && <CleanupPreview cleaners={chosen} onClose={() => setPreview(false)} />}

      <ConfirmDialog
        open={confirm}
        title={t("cleanup.confirmTitle")}
        confirmLabel={t("cleanup.confirm")}
        cancelLabel={t("common.cancel")}
        danger
        onConfirm={() => run(chosen.map((c) => c.id))}
        onCancel={() => setConfirm(false)}
      >
        <p>
          {chosen.length} · <span className="num">{formatBytes(chosenBytes, lang)}</span>
        </p>
        <p className="danger">{t("cleanup.permanent")}</p>
        <button
          className="btn"
          onClick={() => {
            setConfirm(false);
            setPreview(true);
          }}
        >
          {t("preview.button")}
        </button>
        <ul className="paths">
          {chosen.map((c) => (
            <li key={c.id}>
              {tx(c.label)} — {tx(c.effect)}
            </li>
          ))}
        </ul>
      </ConfirmDialog>

      <ConfirmDialog
        open={heavy !== null}
        title={heavy ? tx(heavy.label) : ""}
        confirmLabel={t("cleanup.heavyRun")}
        cancelLabel={t("common.cancel")}
        danger
        confirmDisabled={!heavyAck}
        onConfirm={() => heavy && runHeavy(heavy.id)}
        onCancel={() => {
          setHeavy(null);
          setHeavyAck(false);
        }}
      >
        {heavy && (
          <>
            <p>{tx(heavy.what)}</p>
            {heavy.command && <code>{heavy.command}</code>}
            <p className="danger">{tx(heavy.effect)}</p>
            <label className="check">
              <input type="checkbox" checked={heavyAck} onChange={(e) => setHeavyAck(e.target.checked)} />
              {t("cleanup.heavyAck")}
            </label>
            {!heavyAck && <p className="muted">{t("cleanup.heavyAckHint")}</p>}
            <label className="check">
              <input type="checkbox" checked={restoreFirst} onChange={(e) => setRestoreFirst(e.target.checked)} />
              {t("cleanup.restoreFirst")}
            </label>
            <p className="muted small">{t("cleanup.restoreHint")}</p>
          </>
        )}
      </ConfirmDialog>

      <ConfirmDialog
        open={noRestore !== null}
        title={t("cleanup.noRestoreTitle")}
        confirmLabel={t("cleanup.noRestoreContinue")}
        cancelLabel={t("common.cancel")}
        danger
        onConfirm={() => {
          const id = noRestore!.id;
          setNoRestore(null);
          run([id]);
        }}
        onCancel={() => setNoRestore(null)}
      >
        <p>{t("cleanup.noRestore")}</p>
        {noRestore && <code>{noRestore.detail.split("\n").filter(Boolean).pop()}</code>}
      </ConfirmDialog>
    </>
  );
}
