// Entry of the `recording_overlay` window: the dictation HUD (src/fenetres/hud).
// Under `VITE_MOCK=1` the simulated backend answers, with the window's label.
const start = async (): Promise<void> => {
  if (__MOCK__) {
    const { installMock } = await import("../dev/mock");
    installMock();
    const { mockWindows } = await import("@tauri-apps/api/mocks");
    mockWindows("recording_overlay");
  }
  const { monter } = await import("../fenetres");
  monter("hud");
};

start().catch((error: unknown) => {
  document.body.textContent = String(error);
  throw error;
});

export {};
