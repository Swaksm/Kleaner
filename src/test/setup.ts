import { afterEach, beforeEach, vi } from "vitest";

// Aucun test ne sort sur Internet.
beforeEach(() => {
  vi.stubGlobal("fetch", vi.fn(() => Promise.reject(new Error("no network in tests"))));
});

// Tests d'interface : ce que jsdom n'a pas, et une page propre à chaque test. Les autres (environnement node) n'en ont pas besoin.
if (typeof window !== "undefined") {
  const { cleanup, configure } = await import("@testing-library/react");
  // Une seconde par défaut : trop court sur une machine de GitHub chargée.
  configure({ asyncUtilTimeout: 10_000 });
  const { openUrl, revealItemInDir } = await import("./opener");
  const { resetTauri } = await import("./tauri");
  HTMLDialogElement.prototype.showModal = function () {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function () {
    this.open = false;
  };
  Element.prototype.scrollIntoView = () => {};
  Element.prototype.scrollTo = () => {};
  window.matchMedia = (() => ({ matches: false, addEventListener() {}, removeEventListener() {} })) as unknown as typeof window.matchMedia;
  window.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
  // Toutes les vignettes sont à l'écran.
  window.IntersectionObserver = class {
    constructor(private seen: (e: { isIntersecting: boolean }[]) => void) {}
    observe() {
      this.seen([{ isIntersecting: true }]);
    }
    unobserve() {}
    disconnect() {}
  } as unknown as typeof IntersectionObserver;

  beforeEach(() => {
    resetTauri();
    openUrl.mockClear();
    revealItemInDir.mockClear();
    localStorage.clear();
  });
  afterEach(() => {
    vi.useRealTimers();
    cleanup();
  });
}
