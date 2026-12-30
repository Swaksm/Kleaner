import { useEffect, useState } from "react";
import type { Go } from "../App";
import { Card } from "../components/Card";
import { CleanupPreview } from "../components/CleanupPreview";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { ExportDialog, ImportDialog } from "../components/TaskFiles";
import { TaskWizard } from "../components/TaskWizard";
import { Skeleton } from "../components/Skeleton";
import { StatusPill } from "../components/StatusPill";
import { useT, type Key } from "../i18n/useT";
import { autostartEnabled, deleteTask, enableTask, listCleaners, pauseTasks, pickTasks, runTask, saveTask, taskChoices, type Cleaner, type TaskView } from "../lib/api";
import { formatBytes } from "../lib/format";
import { copyName, fromTemplate, newTask, inTime, lastText, TEMPLATES, useTasks, whenText, type Draft } from "../lib/tasks";

type Message = { status: "ok" | "danger" | "neutral"; text: string };

/** Tâches de nettoyage : les miennes d'abord, puis les modèles. Avec un brouillon, l'assistant prend la place de la liste. */
export function Automation({ draft, setDraft, elevated, go }: { draft: Draft | null; setDraft: React.Dispatch<React.SetStateAction<Draft | null>>; elevated: boolean; go: Go }) {
  const { t, lang, tx } = useT();
  const view = useTasks();
  const [cleaners, setCleaners] = useState<Cleaner[] | null>(null);
  const [apps, setApps] = useState<string[]>([]);
  const [autostart, setAutostart] = useState<boolean | null>(null);
  const [message, setMessage] = useState<Message | null>(null);
  const [menu, setMenu] = useState<number | null>(null);
  const [testing, setTesting] = useState<TaskView | null>(null);
  const [deleting, setDeleting] = useState<TaskView | null>(null);
  const [exporting, setExporting] = useState<number[] | null>(null);
  const [importing, setImporting] = useState<{ name: string; text: string } | null>(null);

  useEffect(() => {
    // Seulement ce qu'une tâche a le droit de lancer (Rust décide, et revérifie à chaque passage).
    Promise.all([listCleaners(), taskChoices()]).then(
      ([v, c]) => {
        const allowed = new Set(c.allowed);
        setCleaners(v.cleaners.filter((x) => allowed.has(x.id)));
        setApps(c.apps);
      },
      (e) => setMessage({ status: "danger", text: String(e) }),
    );
    autostartEnabled().then(setAutostart, () => {});
  }, []);

  // Le menu « ⋯ » se ferme au clic ailleurs ou avec Échap.
  useEffect(() => {
    if (menu === null) return;
    const close = (e: MouseEvent | KeyboardEvent) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !(e.target as Element).closest(".task-more")) setMenu(null);
    };
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", close);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", close);
    };
  }, [menu]);

  if (!view || !cleaners) return message ? <StatusPill status={message.status}>{message.text}</StatusPill> : <Skeleton lines={6} />;

  if (draft)
    return (
      <TaskWizard
        draft={draft}
        setDraft={setDraft}
        cleaners={cleaners}
        apps={apps}
        elevated={elevated}
        autostart={autostart}
        first={!view.tasks.some((x) => x.enabled)}
        onSaved={(error) => {
          setDraft(null);
          setMessage(error ? { status: "danger", text: error } : { status: "ok", text: t("task.saved") });
          autostartEnabled().then(setAutostart, () => {});
        }}
      />
    );

  const names = view.tasks.map((x) => x.task.name);
  const total = view.tasks.reduce((s, x) => s + x.totalBytes, 0);
  const label = (id: string) => {
    const c = cleaners.find((x) => x.id === id);
    return c ? tx(c.label) : id;
  };
  const fail = (e: unknown) => setMessage({ status: "danger", text: String(e) });

  async function run(x: TaskView) {
    setMessage(null);
    try {
      const last = await runTask(x.id, label);
      setMessage({ status: last.result === "error" ? "danger" : last.result === "skipped" ? "neutral" : "ok", text: `${x.task.name} · ${lastText(last, t, lang)}` });
    } catch (e) {
      fail(e);
    }
  }

  async function read(file: File | undefined) {
    if (!file) return;
    setMessage(null);
    // Un fichier de tâches fait quelques Ko : un gros fichier lâché par erreur n'est pas lu.
    if (file.size > 1_000_000) return setMessage({ status: "danger", text: t("error.notTasks") });
    setImporting({ name: file.name, text: await file.text() });
  }

  async function pick() {
    setMessage(null);
    try {
      const file = await pickTasks();
      if (file) setImporting({ name: file[0], text: file[1] });
    } catch (e) {
      fail(e);
    }
  }

  /** Jamais lancée (importée, dupliquée) : l'essai à blanc d'abord, l'assistant l'active ensuite. */
  function toggle(x: TaskView, on: boolean) {
    if (on && !x.last && x.refused.length < x.task.clean.length) return setDraft({ id: x.id, enabled: true, task: allowedOnly(x), step: 3, turnOn: true });
    enableTask(x.id, on).catch(fail);
  }

  const actions = (x: TaskView): [Key, () => void][] => [
    ["task.runNow", () => run(x)],
    ["task.edit", () => setDraft({ id: x.id, enabled: x.enabled, task: x.task })],
    ["task.duplicate", () => saveTask(undefined, { ...allowedOnly(x), name: copyName(x.task.name, names) }, false).catch(fail)],
    ["auto.export", () => setExporting([x.id])],
    ["task.delete", () => setDeleting(x)],
  ];

  return (
    // Un fichier de tâches lâché n'importe où sur la page s'ouvre comme avec « Importer ».
    <div className="page" onDrop={(e) => read(e.dataTransfer.files[0])}>
      <div className="row">
        <button className="btn btn-primary" onClick={() => setDraft({ task: newTask("") })}>
          {t("task.new")}
        </button>
        <button className="btn" onClick={pick}>
          {t("auto.import")}
        </button>
        {view.tasks.length > 0 && (
          <button className="btn" onClick={() => setExporting(view.tasks.map((x) => x.id))}>
            {t("auto.export")}
          </button>
        )}
      </div>
      {message && <StatusPill status={message.status}>{message.text}</StatusPill>}

      {view.paused && view.tasks.length > 0 && (
        <div className="notice row" role="status">
          <strong>{t("auto.allPaused")}</strong>
          <button className="btn" onClick={() => pauseTasks(false).catch(fail)}>
            {t("auto.resume")}
          </button>
        </div>
      )}

      {view.tasks.length === 0 ? (
        <p>{t("auto.empty")}</p>
      ) : (
        <Card title={t("auto.mine")}>
          {total > 0 && (
            <p className="muted">
              {t("auto.total")} <span className="num">{formatBytes(total, lang)}</span>
            </p>
          )}
          <ul className="tasks">
            {view.tasks.map((x) => (
              <li key={x.id}>
                <label className="switch">
                  <input type="checkbox" role="switch" aria-label={x.task.name} checked={x.enabled} onChange={(e) => toggle(x, e.target.checked)} />
                </label>
                <div>
                  <strong>{x.task.name}</strong>
                  <p className="muted small">
                    {whenText(x.task.when, t, lang)}
                    {x.nextRun && !view.paused && ` · ${t("task.nextRun")} ${inTime(x.nextRun, lang)}`}
                  </p>
                  <p className="muted small">{lastText(x.last, t, lang)}</p>
                  {x.refused.length > 0 && (
                    <StatusPill status="warn">
                      {t("task.refused")} {x.refused.map((r) => `${label(r.id)} (${t(`task.why.${r.why}` as Key)})`).join(", ")}
                    </StatusPill>
                  )}
                </div>
                <button className="btn" disabled={x.refused.length === x.task.clean.length} onClick={() => setTesting(x)}>
                  {t("task.test")}
                </button>
                <div className="task-more">
                  <button className="btn" aria-haspopup="menu" aria-expanded={menu === x.id} aria-label={`${t("task.more")} : ${x.task.name}`} title={t("task.more")} onClick={() => setMenu(menu === x.id ? null : x.id)}>
                    ⋯
                  </button>
                  {menu === x.id && (
                    <div className="menu" role="menu">
                      {actions(x).map(([key, act]) => (
                        <button
                          key={key}
                          role="menuitem"
                          onClick={() => {
                            setMenu(null);
                            act();
                          }}
                        >
                          {t(key)}
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              </li>
            ))}
          </ul>
          {autostart === false && (
            <div className="notice row">
              <span className="grow">
                {t("auto.runsWhen")} {t("auto.startOff")}
              </span>
              <button className="btn btn-small" onClick={() => go("settings")}>
                {t("nav.settings")}
              </button>
            </div>
          )}
          <div className="row">
            {autostart !== false && (
              <p className="muted small">
                {t("auto.runsWhen")} {autostart && t("auto.startOn")}
              </p>
            )}
            {!view.paused && view.tasks.some((x) => x.enabled) && (
              <button className="link small" onClick={() => pauseTasks(true).catch(fail)}>
                {t("auto.pause")}
              </button>
            )}
          </div>
        </Card>
      )}

      <h2 className="section-title">{t("auto.templates")}</h2>
      <div className="templates">
        {TEMPLATES.map((id) => {
          const task = fromTemplate(id, t(`template.${id}` as Key), cleaners);
          return (
            <Card key={id} title={task.name}>
              <p>{t(`template.${id}.what` as Key)}</p>
              <p className="muted small">{id === "browsers" ? t("template.browsers.when") : whenText(task.when, t, lang)}</p>
              <button className="btn" onClick={() => setDraft({ task: { ...task, name: names.includes(task.name) ? copyName(task.name, names) : task.name }, step: 3 })}>
                {t("template.use")}
              </button>
            </Card>
          );
        })}
      </div>

      {testing && <CleanupPreview cleaners={cleaners} task={allowedOnly(testing)} onClose={() => setTesting(null)} />}
      {exporting && (
        <ExportDialog
          tasks={view.tasks}
          initial={exporting}
          onClose={(path) => {
            setExporting(null);
            if (path) setMessage({ status: "ok", text: `${t("export.done")} ${path}` });
          }}
        />
      )}
      {importing && (
        <ImportDialog
          file={importing}
          label={label}
          onClose={(added) => {
            setImporting(null);
            if (added !== null) setMessage({ status: "ok", text: t("import.done").replace("{n}", String(added)) });
          }}
        />
      )}
      <ConfirmDialog
        open={deleting !== null}
        title={t("task.deleteTitle").replace("{name}", deleting?.task.name ?? "")}
        confirmLabel={t("task.delete")}
        cancelLabel={t("common.cancel")}
        danger
        onConfirm={() => {
          deleteTask(deleting!.id).catch(fail);
          setDeleting(null);
        }}
        onCancel={() => setDeleting(null)}
      >
        <p>{t("task.deleteText")}</p>
      </ConfirmDialog>
    </div>
  );
}

/** Sans les nettoyages devenus interdits : Rust refuserait toute la tâche. */
const allowedOnly = (x: TaskView) => ({ ...x.task, clean: x.task.clean.filter((id) => !x.refused.some((r) => r.id === id)) });
