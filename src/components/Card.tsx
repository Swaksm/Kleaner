import { useEffect, useRef, useState, type ReactNode } from "react";

/**
 * Carte de page. Avec `fold`, elle se replie sur son titre et un résumé (taille, nombre trouvé) :
 * les pages longues tiennent sur un écran, et l'état ouvert ou fermé est retenu.
 * `reveal` : un lien d'une autre page mène ici, la carte s'ouvre et vient à l'écran.
 */
export function Card({ title, children, fold }: { title?: string; children: ReactNode; fold?: { id: string; summary?: ReactNode; open?: boolean; reveal?: boolean } }) {
  const key = fold && `fold:${fold.id}`;
  const [open, setOpen] = useState(() => {
    try {
      const saved = key ? localStorage.getItem(key) : null;
      return saved === null ? (fold?.open ?? false) : saved === "1";
    } catch {
      return fold?.open ?? false;
    }
  });
  const ref = useRef<HTMLDetailsElement>(null);
  const reveal = !!fold?.reveal;
  useEffect(() => {
    if (!reveal) return;
    setOpen(true);
    // Après l'ouverture et l'affichage de la page.
    requestAnimationFrame(() => ref.current?.scrollIntoView({ block: "start" }));
  }, [reveal]);
  if (!fold) {
    return (
      <section className="card">
        {title && <h2>{title}</h2>}
        {children}
      </section>
    );
  }
  return (
    <details
      ref={ref}
      className="card fold"
      open={open}
      onToggle={(e) => {
        const now = e.currentTarget.open;
        setOpen(now);
        try {
          localStorage.setItem(key!, now ? "1" : "0");
        } catch {}
      }}
    >
      <summary>
        <h2>{title}</h2>
        {fold.summary != null && <span className="fold-summary muted">{fold.summary}</span>}
      </summary>
      {children}
    </details>
  );
}
