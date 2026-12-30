import { useEffect, useState } from "react";
import { useT, type Key } from "../i18n/useT";
import { estimateCleaners, previewTask, saveTask, type Cleaner, type CleanReport, type PreviewView, type Task, type TaskWhen } from "../lib/api";
import { chooseAutostart } from "../lib/autostart";
import { formatBytes } from "../lib/format";
import { appName, dayNames, whenText, type Draft } from "../lib/tasks";
import { useIsStore } from "../lib/store";
import { Card } from "./Card";
import { CleanupPreview } from "./CleanupPreview";
import { SkeletonInline } from "./Skeleton";
import { StatusPill } from "./StatusPill";

const STEPS: Key[] = ["wizard.what", "wizard.when", "wizard.review"];
const GROUPS: Cleaner["group"][] = ["windows", "browsers", "apps", "dev", "system", "heavy", "community"];
const NOTIFY = ["if-freed", "always", "on-error", "never"] as const;

/** Nouvelle tâche ou modification : quoi, quand, vérifier. Rien n'est enregistré avant le dernier bouton. */
export function TaskWizard({
  draft,
  setDraft,
  cleaners,
  apps,
  elevated,
  autostart,
  first,
  onSaved,
}: {
  draft: Draft;
  setDraft: React.Dispatch<React.SetStateAction<Draft | null>>;
  /** Ce qu'une tâche a le droit de lancer. */
  cleaners: Cleaner[];
  apps: string[];
  elevated: boolean;
  autostart: boolean | null;
  /** Aucune autre tâche active : proposer « Démarrer avec Windows » déjà coché. */
  first: boolean;
  onSaved: (error: string | null) => void;
}) {
  const { t, tx } = useT();
  const { task, step = 1 } = draft;
  const [estimates, setEstimates] = useState<Map<string, CleanReport> | null>(null);
  const [startWith, setStartWith] = useState(first && (draft.id === undefined || !!draft.turnOn));
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const store = useIsStore();
  const byId = new Map(cleaners.map((c) => [c.id, c]));

  const change = (patch: Partial<Task>) => setDraft((d) => d && { ...d, task: { ...d.task, ...patch } });
  const option = (patch: Partial<Task["options"]>) => setDraft((d) => d && { ...d, task: { ...d.task, options: { ...d.task.options, ...patch } } });

  useEffect(() => {
    // Venus du Nettoyage ou d'une ancienne tâche : ce qui est interdit dans une tâche ne passe pas.
    change({ clean: task.clean.filter((id) => byId.has(id)) });
    estimateCleaners().then((l) => setEstimates(new Map(l.map((r) => [r.id, r]))), () => setEstimates(new Map()));
  }, []);

  function toStep(n: number) {
    if (n === 3 && !task.name.trim()) {
      const c = byId.get(task.clean[0]);
      change({ name: `${c ? tx(c.label).slice(0, 70) : task.clean[0]}${task.clean.length > 1 ? ` +${task.clean.length - 1}` : ""}` });
    }
    setDraft((d) => d && { ...d, step: n });
  }

  async function save() {
    setSaving(true);
    setError(null);
    try {
      await saveTask(draft.id, task, draft.enabled ?? true);
    } catch (e) {
      setError(String(e));
      setSaving(false);
      return;
    }
    // La tâche est enregistrée : un refus des droits admin ici ne la perd pas.
    onSaved(startWith && autostart === false ? await chooseAutostart(true, elevated).then(() => null, String) : null);
  }

  const w = task.when;
  const blocked = task.clean.length === 0 || (step === 2 && ((w.type === "weekly" && !w.time) || (w.type === "close" && w.apps.length === 0))) || (step === 3 && !task.name.trim());

  return (
    <>
      <h2 className="section-title">{t(draft.id === undefined ? "task.new" : "task.editing")}</h2>
      <ol className="steps">
        {STEPS.map((key, i) => (
          <li key={key} aria-current={i + 1 === step ? "step" : undefined}>
            {i + 1}. {t(key)}
          </li>
        ))}
      </ol>

      {step === 1 && <What task={task} cleaners={cleaners} estimates={estimates} onChange={(clean) => change({ clean })} />}
      {step === 2 && <When task={task} cleaners={cleaners} apps={apps} onWhen={(when) => change({ when })} onOption={option} />}
      {step === 3 && (
        <Review task={task} cleaners={cleaners} onName={(name) => change({ name })}>
          {autostart === false && (
            <label className="check">
              <input type="checkbox" checked={startWith} onChange={(e) => setStartWith(e.target.checked)} />
              <span>
                {t("wizard.autostart")}
                {!elevated && store === false && <span className="muted small block">{t("wizard.autostartAdmin")}</span>}
              </span>
            </label>
          )}
        </Review>
      )}

      {error && <StatusPill status="danger">{error}</StatusPill>}
      <div className="wizard-foot">
        <span className="row">
          <button className="link" onClick={() => setDraft(null)}>
            {t("common.cancel")}
          </button>
          {step > 1 && (
            <button className="btn" onClick={() => toStep(step - 1)}>
              {t("wizard.back")}
            </button>
          )}
        </span>
        <button className="btn btn-primary" disabled={blocked || saving} onClick={() => (step < 3 ? toStep(step + 1) : save())}>
          {t(step < 3 ? "wizard.next" : draft.id === undefined || draft.turnOn ? "wizard.turnOn" : "wizard.save")}
        </button>
      </div>
    </>
  );
}

function What({ task, cleaners, estimates, onChange }: { task: Task; cleaners: Cleaner[]; estimates: Map<string, CleanReport> | null; onChange: (clean: string[]) => void }) {
  const { t, lang, tx } = useT();
  const [query, setQuery] = useState("");
  const [showEmpty, setShowEmpty] = useState(false);
  // Ce qui était coché en arrivant reste affiché même vide, et ne disparaît pas sous la souris en le décochant.
  const [initial] = useState(new Set(task.clean));
  const q = query.trim().toLowerCase();
  const days = task.options.recycleBinMinAgeDays;

  const visible = (c: Cleaner) =>
    q ? tx(c.label).toLowerCase().includes(q) : showEmpty || c.id === "recycle-bin" || initial.has(c.id) || task.clean.includes(c.id) || !estimates || (estimates.get(c.id)?.bytes ?? 0) > 0;
  const note = (c: Cleaner) => {
    if (c.id === "recycle-bin") return days > 0 ? t("wizard.binDays").replace("{n}", String(days)) : t("wizard.binAll");
    const notes = [
      c.close.length > 0 && t("wizard.skippedIfOpen").replace("{app}", c.close.map(appName).join(", ")),
      c.group === "community" && t("wizard.community24h"),
    ].filter(Boolean);
    return notes.length > 0 ? notes.join(" · ") : tx(c.what);
  };
  const shown = cleaners.filter(visible);

  return (
    <Card>
      <input className="search" type="search" aria-label={t("wizard.search")} placeholder={t("wizard.search")} value={query} onChange={(e) => setQuery(e.target.value)} />
      <div className="wizard-list">
        {GROUPS.map((g) => {
          const items = shown.filter((c) => c.group === g).sort((a, b) => (estimates?.get(b.id)?.bytes ?? 0) - (estimates?.get(a.id)?.bytes ?? 0));
          if (items.length === 0) return null;
          return (
            <section key={g}>
              <h3>{t(`group.${g}` as Key)}</h3>
              {items.map((c) => (
                <label key={c.id} className="wizard-item">
                  <input
                    type="checkbox"
                    checked={task.clean.includes(c.id)}
                    onChange={() => onChange(task.clean.includes(c.id) ? task.clean.filter((x) => x !== c.id) : [...task.clean, c.id])}
                  />
                  <span>
                    {tx(c.label)}
                    <span className="muted small block">{note(c)}</span>
                  </span>
                  <span className="num">{estimates ? formatBytes(estimates.get(c.id)?.bytes ?? 0, lang) : <SkeletonInline />}</span>
                </label>
              ))}
            </section>
          );
        })}
        {shown.length === 0 && <p className="muted">{t("filter.none")}</p>}
      </div>
      <label className="check">
        <input type="checkbox" checked={showEmpty} onChange={(e) => setShowEmpty(e.target.checked)} />
        {t("cleanup.showEmpty")}
      </label>
      <p className="muted small">{t("wizard.manualNote")}</p>
    </Card>
  );
}

function When({
  task,
  cleaners,
  apps,
  onWhen,
  onOption,
}: {
  task: Task;
  cleaners: Cleaner[];
  apps: string[];
  onWhen: (w: TaskWhen) => void;
  onOption: (o: Partial<Task["options"]>) => void;
}) {
  const { t, lang } = useT();
  const w = task.when;
  const o = task.options;
  // Applis des nettoyages cochés : le choix le plus probable pour « quand une appli se ferme ».
  const own = [...new Set(cleaners.filter((c) => task.clean.includes(c.id)).flatMap((c) => c.close))].filter((a) => apps.some((x) => x.toLowerCase() === a.toLowerCase()));
  const kinds: [TaskWhen["type"], () => TaskWhen][] = [
    ["startup", () => ({ type: "startup", delayMinutes: 5 })],
    ["every", () => ({ type: "every", every: 7, unit: "days" })],
    ["weekly", () => ({ type: "weekly", day: "sunday", time: "20:00", catchUp: true })],
    ["close", () => ({ type: "close", apps: own })],
  ];

  return (
    <Card>
      <fieldset className="plain-fieldset">
        <legend className="sr-only">{t("wizard.when")}</legend>
        {kinds.map(([type, make]) => (
          <div key={type} className="when">
            <label className="check">
              <input type="radio" name="when" checked={w.type === type} onChange={() => onWhen(make())} />
              {t(`when.${type}` as Key)}
            </label>
            {w.type === type && (
              <div className="when-detail row">
                {w.type === "startup" && (
                  <>
                    {t("when.after")} <NumberField label={t("when.delay")} value={w.delayMinutes} min={0} max={1440} onChange={(delayMinutes) => onWhen({ ...w, delayMinutes })} /> min
                  </>
                )}
                {w.type === "every" && (
                  <>
                    {t("when.each")} <NumberField label={t("when.number")} value={w.every} min={1} max={1000} onChange={(every) => onWhen({ ...w, every })} />
                    <select aria-label={t("when.unit")} value={w.unit} onChange={(e) => onWhen({ ...w, unit: e.target.value as "hours" | "days" })}>
                      <option value="hours">{t("when.hours")}</option>
                      <option value="days">{t("when.days")}</option>
                    </select>
                  </>
                )}
                {w.type === "weekly" && (
                  <>
                    <select aria-label={t("when.day")} value={w.day} onChange={(e) => onWhen({ ...w, day: e.target.value as typeof w.day })}>
                      {dayNames(lang).map(([d, name]) => (
                        <option key={d} value={d}>
                          {name}
                        </option>
                      ))}
                    </select>
                    <input type="time" aria-label={t("when.time")} value={w.time} onChange={(e) => onWhen({ ...w, time: e.target.value })} />
                    <label className="check">
                      <input type="checkbox" checked={w.catchUp} onChange={(e) => onWhen({ ...w, catchUp: e.target.checked })} />
                      {t("when.catchUp")}
                    </label>
                  </>
                )}
                {w.type === "close" && (
                  <>
                    {w.apps.map((a) => (
                      <button key={a} className="chip" aria-label={`${t("when.removeApp")} ${appName(a)}`} onClick={() => onWhen({ ...w, apps: w.apps.filter((x) => x !== a) })}>
                        {appName(a)} <span aria-hidden>×</span>
                      </button>
                    ))}
                    <select aria-label={t("when.addApp")} value="" onChange={(e) => onWhen({ ...w, apps: [...w.apps, e.target.value] })}>
                      <option value="" disabled>
                        {t("when.addApp")}
                      </option>
                      {apps
                        .filter((a) => !w.apps.some((x) => x.toLowerCase() === a.toLowerCase()))
                        .map((a) => (
                          <option key={a} value={a}>
                            {appName(a)}
                          </option>
                        ))}
                    </select>
                    <span className="muted small">{t("when.closeNote")}</span>
                  </>
                )}
              </div>
            )}
          </div>
        ))}
      </fieldset>

      <details className="advanced">
        <summary>{t("wizard.advanced")}</summary>
        <div className="advanced-body">
          <div className="row">
            {t("opt.minAge")} <NumberField label={t("opt.minAge")} value={o.minAgeDays} min={0} max={3650} onChange={(minAgeDays) => onOption({ minAgeDays })} /> {t("when.days")}
          </div>
          {task.clean.includes("recycle-bin") && (
            <div className="row">
              {t("opt.bin")} <NumberField label={t("opt.bin")} value={o.recycleBinMinAgeDays} min={0} max={3650} onChange={(recycleBinMinAgeDays) => onOption({ recycleBinMinAgeDays })} /> {t("when.days")}
              {o.recycleBinMinAgeDays === 0 && <StatusPill status="warn">{t("wizard.binAll")}</StatusPill>}
            </div>
          )}
          <div className="row">
            {t("opt.minFree")} <NumberField label={t("opt.minFree")} value={o.minFreeMb} min={0} max={1_000_000} onChange={(minFreeMb) => onOption({ minFreeMb })} /> {t("opt.minFreeUnit")}
          </div>
          <label className="check">
            <input type="checkbox" checked={o.skipOnBattery} onChange={(e) => onOption({ skipOnBattery: e.target.checked })} />
            {t("opt.battery")}
          </label>
          <label className="check">
            <input type="checkbox" checked={o.skipDuringGame} onChange={(e) => onOption({ skipDuringGame: e.target.checked })} />
            {t("opt.game")}
          </label>
          <label>
            {t("opt.notify")}{" "}
            <select value={o.notify} onChange={(e) => onOption({ notify: e.target.value as (typeof NOTIFY)[number] })}>
              {NOTIFY.map((n) => (
                <option key={n} value={n}>
                  {t(`notify.${n}` as Key)}
                </option>
              ))}
            </select>
          </label>
        </div>
      </details>
    </Card>
  );
}

function Review({ task, cleaners, onName, children }: { task: Task; cleaners: Cleaner[]; onName: (name: string) => void; children: React.ReactNode }) {
  const { t, lang, tx } = useT();
  const [view, setView] = useState<PreviewView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState(false);
  const w = task.when;
  const when = whenText(w, t, lang);
  const entries = [...(view?.entries ?? [])].sort((a, b) => b.bytes - a.bytes);
  const full = entries.filter((e) => e.files > 0);

  // Vrai essai avec les options de la tâche : ce qu'elle supprimerait aujourd'hui.
  useEffect(() => {
    previewTask({ ...task, name: task.name.trim() || "-" }).then(setView, (e) => setError(String(e)));
  }, []);

  return (
    <Card>
      <label>
        {t("wizard.name")} <input className="search" value={task.name} maxLength={80} onChange={(e) => onName(e.target.value)} />
      </label>
      <p>
        <strong>{when.charAt(0).toLocaleUpperCase(lang) + when.slice(1)}</strong>
        {w.type === "weekly" && w.catchUp && ` · ${t("when.catchUp")}`}
      </p>
      <h3>{t("wizard.wouldDelete")}</h3>
      {error ? (
        <StatusPill status="danger">{error}</StatusPill>
      ) : !view ? (
        <span className="loading" role="status">
          <span className="spinner" aria-hidden /> {t("cleanup.estimating")}
        </span>
      ) : (
        <ul className="items">
          {full.map((e) => {
            const c = cleaners.find((x) => x.id === e.id);
            return (
              <li key={e.id}>
                <span>{c ? tx(c.label) : e.id}</span>
                <span className="muted small">
                  <span className="num">{e.files.toLocaleString(lang)}</span> {t("analyse.files")}
                </span>
                <span className="num end">{formatBytes(e.bytes, lang)}</span>
              </li>
            );
          })}
          {full.length < entries.length && <li className="muted small">{t("wizard.nothingNow").replace("{n}", String(entries.length - full.length))}</li>}
        </ul>
      )}
      <button className="link" disabled={!view} onClick={() => setPreview(true)}>
        {t("preview.button")}
      </button>
      <div className="notice">
        {t("wizard.permanent")} {task.clean.includes("recycle-bin") && t("wizard.permanentBin")}
      </div>
      {children}
      {preview && <CleanupPreview cleaners={cleaners} task={task} onClose={() => setPreview(false)} />}
    </Card>
  );
}

/** Nombre borné : le texte reste libre pendant la frappe, la valeur ne change que s'il est valide. */
function NumberField({ label, value, min, max, onChange }: { label: string; value: number; min: number; max: number; onChange: (n: number) => void }) {
  const [text, setText] = useState(String(value));
  return (
    <input
      type="number"
      aria-label={label}
      min={min}
      max={max}
      value={text}
      onChange={(e) => {
        setText(e.target.value);
        const n = Number(e.target.value);
        if (e.target.value !== "" && Number.isInteger(n) && n >= min && n <= max) onChange(n);
      }}
      onBlur={() => setText(String(value))}
    />
  );
}
