// Entry of the main window. With `VITE_MOCK=1` the simulated backend
// (src/dev/mock.ts) is installed first, before any module talks to Tauri;
// `__MOCK__` is a build-time constant, so a production build drops it.
const start = (): Promise<unknown> => {
  if (!__MOCK__) return import("./boot");
  return import("./dev/mock").then(({ installMock }) => {
    installMock();
    return new URLSearchParams(location.search).has("galerie")
      ? import("./dev/galerie")
      : import("./boot");
  });
};

start().catch((error: unknown) => {
  // Nothing rendered yet: say it on the page rather than leave it blank.
  document.body.textContent = String(error);
  throw error;
});
