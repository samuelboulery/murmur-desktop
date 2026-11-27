// Entry of the main window, and of the small windows that load this bundle
// with `?fenetre=pastille` (or `carnet`, `panneau`): those mount their window
// from src/fenetres instead of the shell. With `VITE_MOCK=1` the simulated
// backend (src/dev/mock.ts) is installed first, before any module talks to
// Tauri; `__MOCK__` is a build-time constant, so a production build drops it.
const fenetre = new URLSearchParams(location.search).get("fenetre");

const ouvrir = (): Promise<unknown> =>
  fenetre === null
    ? import("./boot")
    : import("./fenetres").then(({ fenetreDemandee, monter }) => {
        const nom = fenetreDemandee(location.search);
        if (!nom) throw new Error(`unknown window "${fenetre}"`);
        monter(nom);
      });

const start = (): Promise<unknown> => {
  if (!__MOCK__) return ouvrir();
  return import("./dev/mock").then(async ({ installMock }) => {
    installMock();
    if (fenetre !== null) {
      // The simulated window carries the label Rust gives the real one.
      const { mockWindows } = await import("@tauri-apps/api/mocks");
      mockWindows(fenetre);
    }
    return new URLSearchParams(location.search).has("galerie")
      ? import("./dev/galerie")
      : ouvrir();
  });
};

start().catch((error: unknown) => {
  // Nothing rendered yet: say it on the page rather than leave it blank.
  document.body.textContent = String(error);
  throw error;
});

export {};
