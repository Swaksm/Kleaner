import { useEffect, useState } from "react";
import { Card } from "../components/Card";
import { FileName } from "../components/FileName";
import { Intro } from "../components/Intro";
import { ListBar } from "../components/ListBar";
import { EmptyBin } from "../components/EmptyBin";
import { StatusPill } from "../components/StatusPill";
import { TrashConfirm } from "../components/TrashConfirm";
import { useT, type Key } from "../i18n/useT";
import { findAdvice, revealInExplorer, trashAdvice, uninstallSteamGame, type Advice as Tip } from "../lib/api";
import { formatBytes, formatDay } from "../lib/format";

const KINDS: Tip["kind"][] = ["installer", "archive", "game"];

/** Conseils sur des règles simples : installeurs anciens, archives déjà extraites, jeux Steam délaissés. */
export function Advice() {
  const { t, lang } = useT();
  const [list, setList] = useState<Tip[] | null>(null);
  const [running, setRunning] = useState(false);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [confirming, setConfirming] = useState<Tip[]>([]);
  const [message, setMessage] = useState<{ status: "ok" | "danger"; text: string; bin?: boolean } | null>(null);

  const chosen = list?.filter((a) => a.kind !== "game" && selected.has(a.path)) ?? [];

  // Lancée dès l'ouverture de la page (lecture seule) : pas besoin de cliquer.
  useEffect(() => {
    search();
  }, []);

  async function search() {
    setRunning(true);
    setMessage(null);
    try {
      setList(await findAdvice());
      setSelected(new Set());
    } catch (e) {
      setMessage({ status: "danger", text: String(e) });
    } finally {
      setRunning(false);
    }
  }

  function toggle(path: string) {
    const next = new Set(selected);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    setSelected(next);
  }

  async function trash() {
    const items = confirming;
    setConfirming([]);
    try {
      const r = await trashAdvice(items.map((a) => a.path));
      const gone = new Set(items.map((a) => a.path));
      setList((prev) => prev?.filter((a) => !gone.has(a.path)) ?? null);
      setSelected(new Set());
      setMessage({ status: "ok", bin: true, text: `${r.files} — ${t("trash.done")}` });
    } catch (e) {
      setMessage({ status: "danger", text: String(e) });
    }
  }

  return (
    <>
      <Card>
        <Intro short={t("advice.short")} more={t("advice.intro")} />
        <ListBar
          action={t("trash.button")}
          count={chosen.length}
          detail={formatBytes(chosen.reduce((s, a) => s + a.size, 0), lang)}
          empty={!list?.some((a) => a.kind !== "game")}
          none={list?.length === 0 && t("advice.none")}
          busy={running && t("advice.searching")}
          onAction={() => setConfirming(chosen)}
          onAll={() => setSelected(new Set(list?.filter((a) => a.kind !== "game").map((a) => a.path)))}
          onNone={() => setSelected(new Set())}
          again={list ? t("dups.again") : t("advice.search")}
          onAgain={search}
        />
        {message && <StatusPill status={message.status}>{message.text}</StatusPill>}
        {message?.bin && <EmptyBin />}
      </Card>

      {KINDS.map((kind) => {
        const items = list?.filter((a) => a.kind === kind) ?? [];
        if (items.length === 0) return null;
        return (
          <Card key={kind} title={t(`advice.${kind}` as Key)}>
            <p className="muted">{t(`advice.${kind}Hint` as Key)}</p>
            <ul className="items grid-advice">
              {items.map((a) => (
                <li key={a.path}>
                  {a.app_id ? (
                    <div className="program">
                      <strong>{a.name}</strong>
                      <span className="muted path small" title={a.path}>
                        {a.path}
                      </span>
                    </div>
                  ) : (
                    <label className="check" title={a.path}>
                      <input type="checkbox" checked={selected.has(a.path)} onChange={() => toggle(a.path)} />
                      <FileName path={a.path} />
                    </label>
                  )}
                  <span className="num">{formatBytes(a.size, lang)}</span>
                  <span className="muted small">
                    {a.app_id ? `${t("advice.lastPlayed")} ` : ""}
                    {formatDay(a.modified, lang)}
                  </span>
                  {a.app_id ? (
                    <button
                      className="btn btn-small"
                      onClick={() => uninstallSteamGame(a.app_id!).catch((e) => setMessage({ status: "danger", text: String(e) }))}
                    >
                      {t("advice.uninstall")}
                    </button>
                  ) : (
                    <button className="btn btn-small" onClick={() => revealInExplorer(a.path)}>
                      {t("analyse.open")}
                    </button>
                  )}
                </li>
              ))}
            </ul>
          </Card>
        );
      })}

      <TrashConfirm
        items={confirming.map((a) => ({ path: a.path, size: a.size, modified: a.modified }))}
        onConfirm={trash}
        onCancel={() => setConfirming([])}
      />
    </>
  );
}
