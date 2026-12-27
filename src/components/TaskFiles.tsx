import { useEffect, useRef, useState } from "react";
import { useT, type Key } from "../i18n/useT";
import { checkImport, exportTasks, importTasks, type ImportChoice, type ImportItem, type TaskView } from "../lib/api";
import { whenText } from "../lib/tasks";
import { StatusPill } from "./StatusPill";

/** Choix des tâches à écrire dans un fichier `.kleaner.json`. `onClose` reçoit le chemin écrit, ou `null`. */
export function ExportDialog({ tasks, initial, onClose }: { tasks: TaskView[]; initial: number[]; onClose: (path: string | null) => void }) {
  const { t } = useT();
  const ref = useRef<HTMLDialogElement>(null);
  const [ids, setIds] = useState(new Set(initial));
  const [error, setError] = useState<string | null>(null);
  useEffect(() => ref.current?.showModal(), []);

  async function write() {
    setError(null);
    try {
      const chosen = tasks.filter((x) => ids.has(x.id));
      const path = await exportTasks([...ids], chosen.length === 1 ? chosen[0].task.name : "my-tasks");
      if (path) onClose(path);
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <dialog ref={ref} className="dialog" aria-labelledby="export-title" onCancel={() => onClose(null)}>
      <h2 id="export-title">{t("export.title")}</h2>
      <div className="dialog-body">
        {tasks.map((x) => (
          <label key={x.id} className="check">
            <input
              type="checkbox"
              checked={ids.has(x.id)}
              onChange={(e) => {
                const next = new Set(ids);
                if (e.target.checked) next.add(x.id);
                else next.delete(x.id);
                setIds(next);
              }}
            />
            {x.task.name}
          </label>
        ))}
        <p className="muted small">{t("export.note")}</p>
        {error && <StatusPill status="danger">{error}</StatusPill>}
      </div>
      <div className="dialog-actions">
        <button className="btn" onClick={() => onClose(null)}>
          {t("common.cancel")}
        </button>
        <button className="btn btn-primary" disabled={ids.size === 0} onClick={write}>
          {t("export.save")}
        </button>
      </div>
    </dialog>
  );
}

/** Aperçu d'un fichier de tâches : ajoutées, noms déjà pris, refusées. `onClose` reçoit le nombre importé, ou `null`. */
export function ImportDialog({ file, label, onClose }: { file: { name: string; text: string }; label: (id: string) => string; onClose: (added: number | null) => void }) {
  const { t, lang } = useT();
  const ref = useRef<HTMLDialogElement>(null);
  const [items, setItems] = useState<ImportItem[] | null>(null);
  const [choices, setChoices] = useState<ImportChoice[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    ref.current?.showModal();
    checkImport(file.text).then(
      (list) => {
        setItems(list);
        setChoices(list.map((x) => (x.task ? "add" : "skip")));
      },
      (e) => setError(String(e)),
    );
  }, []);

  const count = choices.filter((c) => c !== "skip").length;
  const at = (items ?? []).map((x, i) => ({ x, i }));
  const added = at.filter(({ x }) => x.task && !x.taken);
  const taken = at.filter(({ x }) => x.task && x.taken);
  const ignored = at.filter(({ x }) => !x.task || x.refused.length > 0);
  const detail = (x: ImportItem) => `${whenText(x.task!.when, t, lang)} · ${x.task!.clean.map(label).join(", ")}`;

  async function run() {
    setError(null);
    try {
      onClose(await importTasks(file.text, choices));
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <dialog ref={ref} className="dialog" aria-labelledby="import-title" onCancel={() => onClose(null)}>
      <h2 id="import-title">{t("import.title")}</h2>
      <div className="dialog-body">
        <p className="path" title={file.name}>
          {file.name}
        </p>
        {error && <StatusPill status="danger">{error}</StatusPill>}
        {added.length > 0 && (
          <>
            <h3>{t("import.added")}</h3>
            {added.map(({ x, i }) => (
              <div key={i}>
                <strong>{x.name}</strong>
                <p className="muted small">{detail(x)}</p>
              </div>
            ))}
          </>
        )}
        {taken.length > 0 && (
          <>
            <h3>{t("import.taken")}</h3>
            {taken.map(({ x, i }) => (
              <div key={i} className="row">
                <div className="grow">
                  <strong>{x.name}</strong>
                  <p className="muted small">{detail(x)}</p>
                </div>
                <select aria-label={`${t("import.taken")} : ${x.name}`} value={choices[i]} onChange={(e) => setChoices(choices.map((c, n) => (n === i ? (e.target.value as ImportChoice) : c)))}>
                  <option value="add">{t("import.both")}</option>
                  <option value="replace">{t("import.replace")}</option>
                  <option value="skip">{t("import.skip")}</option>
                </select>
              </div>
            ))}
          </>
        )}
        {ignored.length > 0 && (
          <>
            <h3>{t("import.ignored")}</h3>
            <ul className="plain">
              {ignored.map(({ x, i }) => (
                <li key={i}>
                  {x.name}
                  {x.refused.map((r) => (
                    <p key={r.id} className="muted small">
                      {label(r.id)} : {t(`task.why.${r.why}` as Key)}
                    </p>
                  ))}
                  {x.error && <p className="danger small">{x.error}</p>}
                </li>
              ))}
            </ul>
          </>
        )}
        {count > 0 && <div className="notice">{t("import.note")}</div>}
      </div>
      <div className="dialog-actions">
        <button className="btn" onClick={() => onClose(null)}>
          {t("common.cancel")}
        </button>
        <button className="btn btn-primary" disabled={count === 0} onClick={run}>
          {t("import.run").replace("{n}", String(count))}
        </button>
      </div>
    </dialog>
  );
}
