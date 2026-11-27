// Answers of the simulated backend, one per command, typed on src/bindings.ts.
// A screen that calls a command missing here fails loudly, naming it: add the
// command below (data in the file of its section, invented and neutral).
import type { commands } from "@/bindings";
import { history } from "./dictees";
import { models } from "./modeles";
import { settings } from "./reglages";
import { meetings, meetingsState } from "./reunions";
import {
  ajouterNote,
  dernieresDictees,
  hudState,
  modes,
  murmurSettings,
  notebook,
  pastilleState,
  pasEncore,
} from "./fenetres";

export type Args = Record<string, unknown>;

type Commands = typeof commands;

/** What a command resolves to on the Rust side: `T` for a `Result<T, E>`. */
export type Payload<K extends keyof Commands> =
  Awaited<ReturnType<Commands[K]>> extends infer R
    ? R extends { status: "ok"; data: infer T }
      ? T
      : R
    : never;

/** One answer per command. Throw a string to simulate a Rust `Err`. */
export type CommandFixtures = {
  [K in keyof Commands]?: (args: Args) => Payload<K> | Promise<Payload<K>>;
};

const ok = () => null;

export const commandFixtures: CommandFixtures = {
  // Boot
  getAppSettings: () => settings,
  getDefaultSettings: () => settings,
  getRetiredModels: () => [],
  getWindowsMicrophonePermissionStatus: () => ({
    supported: true,
    overall_access: "allowed",
    device_access: "allowed",
    app_access: "allowed",
    desktop_app_access: "allowed",
  }),
  initializeEnigo: ok,
  initializeShortcuts: ok,
  isUpdateChecksLocked: () => true,
  checkCustomSounds: () => ({ start: false, stop: false }),
  getActiveNotices: () => [],
  getSecureInputStatus: () => ({
    enabled: false,
    sustained: false,
    culprit_pid: null,
    culprit_name: null,
    fallback_active: false,
    covered_bindings: [],
    degraded_bindings: [],
    uncovered_bindings: [],
    recorder_blocked: false,
  }),
  // Devices and models
  getAvailableMicrophones: () => [
    { index: "0", name: "Micro intégré", is_default: true },
  ],
  getAvailableOutputDevices: () => [
    { index: "0", name: "Haut-parleurs", is_default: true },
  ],
  getMicrophoneChannels: () => 1,
  getAvailableAccelerators: () => ({
    transcribe: ["auto", "cpu"],
    gpu_devices: [],
  }),
  getAvailableModels: () => models,
  getCurrentModel: () => "parakeet-tdt-0.6b-v3",
  getLanguageStatus: () => ({ kind: "selected", language: "fr" }),
  isLanguageDetectorDownloaded: () => true,

  // Dictées
  getHistoryEntries: () => ({ entries: history, has_more: false }),

  // Réunions
  getMeetingsState: () => meetingsState,
  listMeetings: () => meetings,

  // Fenêtres (HUD, pastille, carnet, panneau)
  getHudState: hudState,
  listModes: () => ({ modes, active_id: murmurSettings.active_mode_id }),
  getMurmurSettings: () => murmurSettings,
  setActiveMode: ok,
  listDictations: () => dernieresDictees,
  copyDictation: ok,
  getPastilleState: () => pastilleState,
  answerMeetingProposal: ({ answer }) =>
    answer === "never_for_app" ? pasEncore("answer_meeting_proposal")() : null,
  continueMeetingRecording: ok,
  stopMeetingRecording: ok,
  pauseMeetingRecording: ok,
  resumeMeetingRecording: ok,
  addMeetingMarker: () => ({ id: 9, position_ms: 767_000, text: null }),
  setPastilleCollapsed: ok,
  dismissPastille: ok,
  processMeetingJob: ok,
  pastilleDragEnded: () => "top_center",
  getMeetingNotebook: () => notebook,
  addMeetingNote: ({ text }) => ajouterNote(text),
  startMeeting: ok,
  openMainWindow: ok,
  openWindow: ok,
  closeWindow: ok,
  quitApp: ok,
};

/** Plugin commands, by their full name ("plugin:window|is_decorated"). */
export const pluginFixtures: Record<string, (args: Args) => unknown> = {
  "plugin:app|version": () => "0.10.2",
  "plugin:window|is_decorated": () => false,
  "plugin:window|is_maximized": () => false,
  "plugin:window|minimize": ok,
  "plugin:window|toggle_maximize": ok,
  "plugin:window|close": ok,
  "plugin:macos-permissions|check_accessibility_permission": () => true,
  "plugin:macos-permissions|check_microphone_permission": () => true,
};
