import { useEffect, useState } from "react";
import { Card } from "../components/Card";
import { FileName } from "../components/FileName";
import { Intro } from "../components/Intro";
import { ListBar } from "../components/ListBar";
import { EmptyBin } from "../components/EmptyBin";
import { StatusPill } from "../components/StatusPill";
import { TrashConfirm } from "../components/TrashConfirm";
import { useT, type Key } from "../i18n/useT";
import { findShortcuts, isElevated, revealInExplorer, trashShortcuts, type BrokenShortcut } from "../lib/api";
import { formatDay } from "../lib/format";

/** Raccourcis du Bureau, du menu Démarrer et de la barre des tâches dont la cible n'existe plus. */
export function Shortcuts() {
  const { t, lang } = useT();
  const [list, setList] = useState<BrokenShortcut[] | null>(null);
  const [running, setRunning] = useState(false);
  const [elevated, setElevated] = useState(false);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [confirming, setConfirming] = useState<BrokenShortcut[]>([]);
  const [message, setMessage] = useState<{ status: "ok" | "danger"; text: string; bin?: boolean } | null>(null);

  useEffect(() => {
    isElevated().then(setElevated, () => {});
  }, []);

  const usable = (s: BrokenShortcut) => !s.machine || elevated;
  const chosen = list?.filter((s) => selected.has(s.path) && usable(s)) ?? [];

  // Lancée dès l'ouverture de la page (lecture seule) : pas besoin de cliquer.
  useEffect(() => {
    search();
  }, []);

  async function search() {
    setRunning(true);
    setMessage(null);
    try {
      const found = await findShortcuts();
      setList(found);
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
      const r = await trashShortcuts(items.map((s) => s.path));
      const gone = new Set(items.map((s) => s.path));
      setList((prev) => prev?.filter((s) => !gone.has(s.path)) ?? null);
      setSelected(new Set());
      setMessage({ status: "ok", bin: true, text: `${r.files} — ${t("trash.done")}` });
    } catch (e) {
      setMessage({ status: "danger", text: String(e) });
    }
  }

  return (
    <>
      <Card>
        <Intro short={t("shortcuts.short")} more={t("shortcuts.intro")} />
        <ListBar
          action={t("trash.button")}
          count={chosen.length}
          empty={!list?.length}
          none={list?.length === 0 && t("shortcuts.none")}
          busy={running && t("shortcuts.searching")}
          onAction={() => setConfirming(chosen)}
          onAll={() => setSelected(new Set(list?.filter(usable).map((s) => s.path)))}
          onNone={() => setSelected(new Set())}
          again={list ? t("dups.again") : t("shortcuts.search")}
          onAgain={search}
        />
        {message && <StatusPill status={message.status}>{message.text}</StatusPill>}
        {message?.bin && <EmptyBin />}
      </Card>

      {list && list.length > 0 && (
        <Card>
          <ul className="items grid-shortcuts">
            {list.map((s) => (
              <li key={s.path}>
                <label className="check" title={usable(s) ? s.path : t("shortcuts.adminOnly")}>
                  <input type="checkbox" checked={selected.has(s.path)} disabled={!usable(s)} onChange={() => toggle(s.path)} />
                  <FileName path={s.path}>
                    <span className="muted path small">
                      {t("shortcuts.target")} {s.target}
                    </span>
                  </FileName>
                </label>
                <span className="muted small">{t(`shortcuts.place.${s.place}` as Key)}</span>
                <span className="muted small">{formatDay(s.modified, lang)}</span>
                <button className="btn btn-small" onClick={() => revealInExplorer(s.path)}>
                  {t("analyse.open")}
                </button>
              </li>
            ))}
          </ul>
        </Card>
      )}

      <TrashConfirm
        items={confirming.map((s) => ({ path: s.path, size: 0, modified: s.modified }))}
        onConfirm={trash}
        onCancel={() => setConfirming([])}
      />
    </>
  );
}
