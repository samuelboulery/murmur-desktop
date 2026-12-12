// Simulated backend for `VITE_MOCK=1`: the app runs in a plain browser, its
// commands answered from src/dev/fixtures. Never part of a production build
// (src/main.tsx imports it behind the `__MOCK__` constant).
import { emit } from "@tauri-apps/api/event";
import {
  mockConvertFileSrc,
  mockIPC,
  mockWindows,
} from "@tauri-apps/api/mocks";
import { commandFixtures, pluginFixtures, type Args } from "./fixtures";

/** "getAppSettings" -> "get_app_settings": the bindings' own naming rule. */
const snake = (name: string) =>
  name.replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`);

const handlers = new Map<string, (args: Args) => unknown>();
for (const [name, handler] of Object.entries(commandFixtures)) {
  handlers.set(snake(name), handler as (args: Args) => unknown);
}
for (const [name, handler] of Object.entries(pluginFixtures)) {
  handlers.set(name, handler);
}

/** Commands that reached the mock without a fixture, for tests to assert on. */
const missing = new Set<string>();

export interface KlythiMock {
  /** Sends a backend event, as Rust would: `emit("meetings-state", state)`. */
  emit: (event: string, payload?: unknown) => Promise<void>;
  /** Commands called without a fixture since load. */
  missing: () => string[];
}

declare global {
  interface Window {
    klythiMock?: KlythiMock;
  }
}

/** `?plateforme=macos` simulates the Mac; Windows otherwise. */
const platformFromUrl = () =>
  new URLSearchParams(location.search).get("plateforme") === "macos"
    ? "macos"
    : "windows";

export const installMock = () => {
  const platform = platformFromUrl();
  // Read synchronously by @tauri-apps/plugin-os.
  (window as unknown as Record<string, unknown>).__TAURI_OS_PLUGIN_INTERNALS__ =
    {
      platform,
      os_type: platform,
      family: platform === "windows" ? "windows" : "unix",
      version: platform === "windows" ? "10.0.26100" : "26.0.0",
      arch: platform === "windows" ? "x86_64" : "aarch64",
      eol: platform === "windows" ? "\r\n" : "\n",
      exe_extension: platform === "windows" ? "exe" : "",
    };
  mockWindows("main");
  // `convertFileSrc` (media playback) needs the protocol of the platform.
  mockConvertFileSrc(platform);
  mockIPC(
    (cmd, payload) => {
      const handler = handlers.get(cmd);
      if (!handler) {
        missing.add(cmd);
        const error = new Error(
          `mock: no fixture for command "${cmd}" (add it to src/dev/fixtures)`,
        );
        console.error(error.message, payload);
        throw error;
      }
      return handler((payload ?? {}) as Args);
    },
    { shouldMockEvents: true },
  );
  window.klythiMock = {
    emit: (event, payload) => emit(event, payload),
    missing: () => [...missing].sort(),
  };
  document.documentElement.dataset.mock = platform;
};
