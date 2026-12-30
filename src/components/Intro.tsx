import { useState } from "react";
import { useT } from "../i18n/useT";

/** En tête de page ou de carte : une phrase (à quoi ça sert, ce que ça risque), le détail sur demande. */
export function Intro({ short, more }: { short: string; more: string }) {
  const { t } = useT();
  const [open, setOpen] = useState(false);
  return (
    <div className="intro">
      <p>
        {short}{" "}
        <button className="more" aria-expanded={open} onClick={() => setOpen(!open)}>
          {t(open ? "common.less" : "common.more")}
        </button>
      </p>
      {open && <p className="muted small">{more}</p>}
    </div>
  );
}
