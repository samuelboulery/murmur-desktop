import { defineConfig, devices } from "@playwright/test";

// The UI is checked in a headless browser against the simulated backend
// (VITE_MOCK=1, src/dev/mock.ts): the Tauri app itself is never launched.
// Off 1420 by default, which `tauri dev` holds.
const port = Number(process.env.KLYTHI_PORT ?? 1477);
const baseURL = `http://localhost:${port}`;

export default defineConfig({
  testDir: "./tests",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: 0,
  reporter: [["list"]],
  use: {
    // Animations end at once: captures do not catch a screen mid-fade.
    reducedMotion: "reduce",
    baseURL,
    headless: true,
    viewport: { width: 1040, height: 700 },
    colorScheme: "dark",
    locale: "fr-FR",
    trace: "off",
  },
  projects: [
    {
      name: "chromium",
      use: {
        ...devices["Desktop Chrome"],
        viewport: { width: 1040, height: 700 },
      },
    },
  ],
  webServer: {
    command: `pnpm exec vite --port ${port} --strictPort`,
    env: { VITE_MOCK: "1" },
    url: baseURL,
    reuseExistingServer: !process.env.CI,
    timeout: 60_000,
  },
});
