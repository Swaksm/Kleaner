import { useEffect, useState } from "react";
import { listDrives, onScanDone, onScanProgress, startScan, type DriveInfo, type ScanProgress } from "./api";
import { useDiskVersion } from "./busy";
import { setScanResult } from "./scanStore";

/** L'analyse, lancée depuis l'Accueil, Fichiers ou F5 : un seul état pour toute l'appli (appelé une fois, dans App). */
export function useScan() {
  const [progress, setProgress] = useState<(ScanProgress & { start: number }) | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [drives, setDrives] = useState<DriveInfo[]>([]);
  const [roots, setRoots] = useState<Set<string>>(new Set());
  // Espace libre relu après chaque action qui modifie le disque.
  const disk = useDiskVersion();

  useEffect(() => {
    if (disk > 0) listDrives().then(setDrives, () => {});
  }, [disk]);

  useEffect(() => {
    // Disques internes cochés par défaut ; clés USB et lecteurs réseau à cocher soi-même.
    listDrives().then((d) => {
      setDrives(d);
      setRoots(new Set(d.filter((x) => x.kind === "fixed").map((x) => x.root)));
    }, () => {});
    const unlisten = [
      onScanProgress((p) => setProgress((prev) => prev && { ...p, start: prev.start })),
      onScanDone((result) => {
        setScanResult(result);
        setProgress(null);
      }),
    ];
    unlisten.forEach((u) => u.catch(() => {}));
    return () => unlisten.forEach((u) => u.then((f) => f()).catch(() => {}));
  }, []);

  function start() {
    // Déjà en cours (F5 répété) : on ne relance pas.
    if (progress) return;
    setError(null);
    setProgress({ files: 0, bytes: 0, denied: 0, start: Date.now() });
    startScan(drives.length > 0 ? [...roots] : undefined).catch((e) => {
      setProgress(null);
      setError(String(e));
    });
  }

  return { progress, error, drives, roots, setRoots, start, canStart: drives.length === 0 || roots.size > 0 };
}

export type Scan = ReturnType<typeof useScan>;
