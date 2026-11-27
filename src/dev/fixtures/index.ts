// Answers of the simulated backend, one per command, typed on src/bindings.ts.
// A screen that calls a command missing here fails loudly, naming it: add the
// command below (data in the file of its section, invented and neutral).
import type { commands } from "@/bindings";
import * as dictees from "./dictees";
import * as modes from "./modes";
import {
  MODELE_COURANT,
  auxModels,
  knownPeople,
  localTextModels,
  marquerTelecharge,
  modelesSimules,
  oublierTelecharge,
  textModelStatus,
} from "./modeles";
import {
  murmurSettings,
  reglagesSimules,
  settings,
  summaryTemplates,
} from "./reglages";
import * as reunions from "./reunions";
import {
  ajouterNote,
  hudState,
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
  getAppSettings: () => reglagesSimules(),
  getDefaultSettings: () => settings,
  getRetiredModels: () => [],
  getWindowsMicrophonePermissionStatus: () => {
    // `?micro=refuse`: the microphone is denied in the Windows privacy settings.
    const acces = location.search.includes("micro=refuse")
      ? "denied"
      : "allowed";
    return {
      supported: true,
      overall_access: acces,
      device_access: acces,
      app_access: acces,
      desktop_app_access: acces,
    };
  },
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
  getAvailableModels: () => modelesSimules(),
  getCurrentModel: () => MODELE_COURANT,
  downloadModel: (args) => {
    marquerTelecharge(args.modelId as string);
    return null;
  },
  cancelDownload: (args) => {
    oublierTelecharge(args.modelId as string);
    return null;
  },
  deleteModel: (args) => {
    oublierTelecharge(args.modelId as string);
    return null;
  },
  setActiveModel: ok,
  completeOnboarding: ok,
  getLanguageStatus: () => ({ kind: "selected", language: "fr" }),
  isLanguageDetectorDownloaded: () => true,

  // Réglages et Modèles
  updateTextReplacements: (args) => {
    settings.text_replacements =
      args.replacements as typeof settings.text_replacements;
    return null;
  },
  updateCustomWords: (args) => {
    settings.custom_words = args.words as string[];
    return null;
  },
  updateHistoryLimit: (args) => {
    settings.history_limit = args.limit as number;
    return null;
  },
  changeFillerWordRemovalEnabledSetting: (args) => {
    settings.filler_word_removal_enabled = args.enabled as boolean;
    return null;
  },
  getMurmurSettings: () => murmurSettings,
  setMurmurSettings: (args) => {
    Object.assign(murmurSettings, args.settings);
    return murmurSettings;
  },
  listSummaryTemplates: () => summaryTemplates,
  getTextModelStatus: () => ({
    ...textModelStatus,
    source: murmurSettings.text_model.source,
  }),
  listLocalTextModels: () => {
    // `?echec=modeles`: the catalog cannot be read.
    if (location.search.includes("echec=modeles"))
      throw { code: "io", message: "cannot read the models folder" };
    return localTextModels;
  },
  downloadTextModel: ok,
  cancelTextModelDownload: ok,
  deleteTextModel: ok,
  startTextServer: ok,
  stopTextServer: ok,
  downloadAuxModels: ok,
  cancelAuxModelsDownload: ok,
  deleteAuxModels: ok,
  forgetKnownPerson: ok,
  testTextModel: () => ({ answer: "Bonjour.", elapsed_ms: 840 }),
  listOllamaModels: () => ["gemma3:4b", "qwen3:8b"],
  getVoicesStatus: () => ({
    enabled: true,
    tool_found: true,
    models_ready: false,
  }),
  listAuxModels: () => auxModels,
  listKnownPeople: () => knownPeople,

  // Dictées
  listDictations: (a) => dictees.listDictations(a.query as never),
  getDictation: (a) => dictees.getDictation(a.id as number),
  trashDictations: (a) => dictees.trashDictations(a.ids as number[]),
  trashAllDictations: () => dictees.trashAllDictations(),
  restoreDictation: (a) => dictees.restoreDictation(a.id as number),
  purgeDictation: (a) => dictees.purgeDictation(a.id as number),
  emptyDictationTrash: () => dictees.emptyDictationTrash(),
  copyDictation: ok,
  reprocessDictation: (a) =>
    dictees.reprocessDictation(a.id as number, a.modeId as string),
  setDictationText: (a) =>
    dictees.setDictationText(a.id as number, a.text as string),
  exportDictations: ok,
  // Modes
  listModes: () => modes.listModes(),
  createMode: (a) => modes.createMode(a.draft as never),
  updateMode: (a) => modes.updateMode(a.mode as never),
  deleteMode: (a) => modes.deleteMode(a.id as string),
  reorderModes: (a) => modes.reorderModes(a.ids as string[]),
  setActiveMode: (a) => modes.setActiveMode(a.id as string),
  listRunningApps: () => modes.listRunningApps(),
  suspendAllBindings: ok,
  resumeAllBindings: ok,

  // Réunions
  getMeetingsState: () => reunions.meetingsState,
  listMeetings: (a) => reunions.listMeetings(a.query as string),
  openProject: (a) => reunions.ouvrirProjet(a.id as string),
  closeProject: ok,
  renameMeeting: (a) => reunions.renommer(a.id as string, a.title as string),
  deleteMeeting: (a) => reunions.supprimer(a.id as string),
  setMeetingActionDone: (a) =>
    reunions.cocher(a.id as string, a.index as number, a.done as boolean),
  renameMeetingSpeaker: (a) =>
    reunions.renommerVoix(a.id as string, a.from as string, a.to as string),
  summarizeMeeting: (a) => reunions.resumer(a.id as string),
  titleMeeting: (a) => reunions.titrer(a.id as string),
  askMeeting: (a) => reunions.demander(a.id as string, a.question as string),
  askMeetings: (a) => reunions.demanderATous(a.question as string),
  listUnnamedVoices: (a) => reunions.voixSansNom(a.id as string),
  separateVoices: ok,
  revealProjectSource: ok,
  openMeetingRecordingsFolder: ok,
  retryMeetingJob: ok,
  dismissMeetingJob: () => undefined,
  exportFileName: (a) =>
    reunions.nomDeFichier(a.id as string, a.format as string),
  exportProjectText: (a) => reunions.texteExporte(a.id as string),
  exportProject: (a) => a.path as string,

  // Fenêtres (HUD, pastille, carnet, panneau)
  getHudState: hudState,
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
  startMeeting: (a) => reunions.demarrer(a.request),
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
  "plugin:dialog|save": () => "C:\\Exports\\export-reunion",
  "plugin:macos-permissions|check_accessibility_permission": () => true,
  "plugin:macos-permissions|check_microphone_permission": () => true,
};
