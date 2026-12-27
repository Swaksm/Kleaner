import { useEffect, useRef, useState } from "react";
import { StatusPill } from "./components/StatusPill";
import { BusyOverlay } from "./components/BusyOverlay";
import { useBusy } from "./lib/busy";
import { Disclaimer, isDisclaimerAccepted } from "./components/Disclaimer";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { isMovedPending, Moved } from "./components/Moved";
import { NavIcon } from "./components/NavIcon";
import { SearchDialog } from "./components/SearchDialog";
import { isSetupDone, Setup } from "./components/Setup";
import { isTourPending, Tour } from "./components/Tour";
import { applyPendingAutostart } from "./lib/autostart";
import { UpdateBanner } from "./components/UpdateBanner";
import { useT, type Key } from "./i18n/useT";
import { isElevated, relaunchAdmin } from "./lib/api";
import { friendlyError } from "./lib/errors";
import { lastTab, PAGES, rememberTab, SECTIONS, sectionOf, tabKey, TABS, type Page, type Section } from "./lib/nav";
import { newTask, type Draft } from "./lib/tasks";
import { useScan } from "./lib/useScan";
import { Analyse } from "./pages/Analyse";
import { Automation } from "./pages/Automation";
import { Cleanup } from "./pages/Cleanup";
import { Duplicates } from "./pages/Duplicates";
import { Health } from "./pages/Health";
import { Home } from "./pages/Home";
import { OneDrive } from "./pages/OneDrive";
import { Journal } from "./pages/Journal";
import { Media } from "./pages/Media";
import { Programs } from "./pages/Programs";
import { Projects } from "./pages/Projects";
import { Settings } from "./pages/Settings";
import { Shortcuts } from "./pages/Shortcuts";
import { Advice } from "./pages/Advice";
import { Startup } from "./pages/Startup";
import { Updates } from "./pages/Updates";

// Pages lentes gardées montées après leur première visite : leurs résultats survivent aux changements de page.
// Analyse aussi : filtres et tris de la liste.
const KEEP: Page[] = ["analyse", "programs", "startup", "health", "updates", "advice", "duplicates", "shortcuts"];
// Préchargées peu après l'ouverture de la fenêtre : lecture seule, rien sur Internet (Windows Update et winget restent sur clic).
// Doublons : non, la recherche relit les fichiers de la dernière analyse.
const PRELOAD: Page[] = ["programs", "startup", "health", "updates", "advice", "shortcuts"];

/** Détail voulu à l'arrivée : cocher les nettoyages sans risque, déplier les restes, filtrer le Journal sur les tâches. */
export type Hint = "safe" | "leftovers" | "tasks";
export type Go = (page: Page, hint?: Hint) => void;

/** Mode « demo » : la page vient de l'adresse (?page=health), pour les captures d'écran. */
const demo = import.meta.env.MODE === "demo" ? new URLSearchParams(location.search) : null;

function App() {
  const { t } = useT();
  const [accepted, setAccepted] = useState(isDisclaimerAccepted());
  // Le mode demo (captures) saute l'assistant.
  const [setupDone, setSetupDone] = useState(!!demo || isSetupDone());
  const [page, setPage] = useState<Page>(PAGES.find((p) => p === demo?.get("page")) ?? "home");
  const [hint, setHint] = useState<Hint | null>(null);
  const [elevated, setElevated] = useState(false);
  const [adminError, setAdminError] = useState<string | null>(null);
  const [kept, setKept] = useState<Set<Page>>(new Set());
  // Visite guidée : après l'assistant du premier lancement, ou depuis les Paramètres (demo : ?tour).
  const [tour, setTour] = useState(demo ? demo.has("tour") : isTourPending());
  const [moved, setMoved] = useState(demo ? demo.has("moved") : isMovedPending());
  const [search, setSearch] = useState(false);
  // Tâche en cours de création : gardée si l'utilisateur va voir une autre page.
  const [draft, setDraft] = useState<Draft | null>(null);
  const scan = useScan();
  const busy = useBusy() !== null;
  const content = useRef<HTMLElement>(null);
  const section = sectionOf(page);
  const tabs: readonly Page[] = section in TABS ? TABS[section as Section] : [];

  const go: Go = (p, h) => {
    setPage(p);
    setHint(h ?? null);
    rememberTab(p);
    content.current?.scrollTo(0, 0);
  };

  function startScan() {
    go("home");
    scan.start();
  }

  function automate(ids: string[]) {
    setDraft({ task: newTask("", ids) });
    go("auto");
  }

  useEffect(() => {
    setKept((k) => (k.has(page) || !KEEP.includes(page) ? k : new Set(k).add(page)));
  }, [page]);

  // Demo ?autoscan : une analyse part dès que les disques sont connus.
  useEffect(() => {
    if (demo?.has("autoscan") && scan.drives.length > 0) scan.start();
  }, [scan.drives.length > 0]);

  const ready = accepted && setupDone;
  useEffect(() => {
    if (!ready) return;
    const timer = window.setTimeout(() => setKept((k) => new Set([...k, ...PRELOAD])), 2000);
    return () => clearTimeout(timer);
  }, [ready]);

  // Raccourcis : Ctrl+1…5 pour les espaces, Ctrl+K pour chercher, F5 relance l'analyse (au lieu de recharger la fenêtre).
  // Recharger la fenêtre n'est jamais permis : pendant une action, Rust continue seul, sans écran d'attente ni résultat.
  // Le menu du clic droit (Actualiser) est retiré aussi, sauf dans les champs de saisie (copier, coller).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const key = e.key.toLowerCase();
      const ctrl = e.ctrlKey && !e.altKey && !e.shiftKey;
      const reload = key === "f5" || (e.ctrlKey && key === "r");
      if (reload || (ctrl && key === "k")) e.preventDefault();
      // Pas pendant une action ni derrière une fenêtre ouverte : changer de page ne doit rien interrompre.
      if (!ready || tour || busy || document.querySelector("dialog[open]")) return;
      if (ctrl && /^[1-5]$/.test(key)) {
        e.preventDefault();
        go(lastTab(SECTIONS[Number(key) - 1]));
      } else if (ctrl && key === "k") setSearch(true);
      else if (reload) startScan();
    };
    const onMenu = (e: MouseEvent) => {
      if (!(e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement)) e.preventDefault();
    };
    // Un fichier lâché sur la fenêtre s'ouvrirait à la place de Kleaner ; la page Automatisation lit les siens elle-même.
    const onDrop = (e: DragEvent) => e.preventDefault();
    window.addEventListener("keydown", onKey);
    window.addEventListener("contextmenu", onMenu);
    window.addEventListener("dragover", onDrop);
    window.addEventListener("drop", onDrop);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("contextmenu", onMenu);
      window.removeEventListener("dragover", onDrop);
      window.removeEventListener("drop", onDrop);
    };
  });

  useEffect(() => {
    isElevated().then((e) => {
      setElevated(e);
      // Choix « démarrer avec Windows » fait avant la relance en admin.
      if (e) applyPendingAutostart().catch(() => {});
    }, () => {});
  }, []);

  if (!accepted) return <Disclaimer onAccept={() => setAccepted(true)} />;
  if (!setupDone)
    return (
      <Setup
        elevated={elevated}
        onDone={() => {
          setSetupDone(true);
          setMoved(false);
          setTour(isTourPending());
        }}
      />
    );

  const sectionName = (s: string) => t(`nav.${s}` as Key);
  const item = (s: Section | "journal" | "settings") => {
    const n = (SECTIONS as readonly string[]).indexOf(s) + 1;
    return (
      <button
        key={s}
        data-tour={`nav-${s}`}
        className="nav-item"
        aria-label={sectionName(s)}
        aria-current={section === s ? "page" : undefined}
        title={n > 0 ? `${sectionName(s)} (Ctrl+${n})` : sectionName(s)}
        onClick={() => go(n > 0 ? lastTab(s as Section) : (s as Page))}
      >
        <NavIcon page={s} />
        <span className="nav-label">{sectionName(s)}</span>
      </button>
    );
  };

  /** Flèches, Début et Fin entre les onglets, comme partout dans Windows. */
  function onTabKey(e: React.KeyboardEvent) {
    const at = tabs.indexOf(page);
    const to = { ArrowRight: (at + 1) % tabs.length, ArrowLeft: (at + tabs.length - 1) % tabs.length, Home: 0, End: tabs.length - 1 }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    go(tabs[to]);
    (e.currentTarget.children[to] as HTMLElement).focus();
  }

  const entries = [
    ...PAGES.map((p) => {
      const s = sectionOf(p);
      const alone = !(s in TABS) || TABS[s as Section].length === 1;
      return { label: alone ? sectionName(s) : `${t(tabKey(p))} · ${sectionName(s)}`, run: () => go(p) };
    }),
    { label: t("task.new"), run: () => automate([]) },
    { label: t("home.scan"), run: startScan },
  ];

  const pages: Record<Page, () => React.ReactNode> = {
    home: () => <Home scan={scan} onScan={startScan} go={go} />,
    analyse: () => <Analyse scan={scan} onScan={startScan} />,
    media: () => <Media />,
    onedrive: () => <OneDrive />,
    cleanup: () => <Cleanup quick={hint === "safe"} onQuickDone={() => setHint(null)} go={go} onAutomate={automate} />,
    duplicates: () => <Duplicates />,
    advice: () => <Advice />,
    projects: () => <Projects />,
    shortcuts: () => <Shortcuts />,
    auto: () => <Automation draft={draft} setDraft={setDraft} elevated={elevated} go={go} />,
    programs: () => <Programs revealLeftovers={hint === "leftovers"} />,
    startup: () => <Startup />,
    health: () => <Health />,
    updates: () => <Updates />,
    journal: () => <Journal onlyTasks={hint === "tasks"} />,
    settings: () => (
      <Settings
        onTour={() => {
          go("home");
          setTour(true);
        }}
        onMoved={() => setMoved(true)}
      />
    ),
  };

  return (
    <>
      <div className="shell">
        <nav className="sidebar" aria-label="Kleaner">
          <div className="brand">
            <span className="brand-logo" aria-hidden />
            <span className="nav-label">Kleaner</span>
          </div>
          {SECTIONS.map(item)}
          <div className="nav-footer" data-tour="footer">
            {elevated ? (
              <span className="nav-item nav-admin" title={t("admin.badge")}>
                <NavIcon page="health" />
                <span className="nav-label">{t("admin.badge")}</span>
              </span>
            ) : (
              // Toujours visible : la relance en admin était cachée dans Nettoyage et Paramètres.
              <button className="nav-item" aria-label={t("admin.relaunch")} title={t("admin.why")} onClick={() => relaunchAdmin().catch((e) => setAdminError(friendlyError(String(e))))}>
                <NavIcon page="admin" />
                <span className="nav-label">{t("admin.relaunch")}</span>
              </button>
            )}
            {item("journal")}
            {item("settings")}
          </div>
        </nav>
        <main className="content" ref={content}>
          <UpdateBanner />
          {adminError && <StatusPill status="danger">{adminError}</StatusPill>}
          <h1>{sectionName(section)}</h1>
          {tabs.length > 1 && (
            <div className="tabs" role="tablist" aria-label={sectionName(section)} onKeyDown={onTabKey}>
              {tabs.map((p) => (
                <button key={p} role="tab" data-tab={p} aria-selected={p === page} tabIndex={p === page ? 0 : -1} onClick={() => go(p)}>
                  {t(tabKey(p))}
                </button>
              ))}
            </div>
          )}
          {!KEEP.includes(page) && (
            <div key={page} className="page">
              <ErrorBoundary resetKey={page}>{pages[page]()}</ErrorBoundary>
            </div>
          )}
          {KEEP.filter((p) => kept.has(p)).map((p) => (
            <div key={p} className="page" hidden={page !== p}>
              <ErrorBoundary resetKey={page}>{pages[p]()}</ErrorBoundary>
            </div>
          ))}
        </main>
      </div>
      {search && <SearchDialog entries={entries} onClose={() => setSearch(false)} />}
      {tour ? <Tour onClose={() => setTour(false)} /> : moved && <Moved go={go} onClose={() => setMoved(false)} />}
      <BusyOverlay />
    </>
  );
}

export default App;
