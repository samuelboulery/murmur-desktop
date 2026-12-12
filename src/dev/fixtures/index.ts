// Answers of the simulated backend, one per command, typed on src/bindings.ts.
// A screen that calls a command missing here fails loudly, naming it: add the
// command below (data in the file of its section, invented and neutral).
import type { commands, MacPermission } from "@/bindings";
import * as dictees from "./dictees";
import * as modes from "./modes";
import * as transcriptions from "./transcriptions";
import {
  MODELE_COURANT,
  auxModels,
  engineState,
  knownPeople,
  localTextModels,
  marquerTelecharge,
  modelesSimules,
  oublierTelecharge,
  textModelStatus,
} from "./modeles";
import {
  importerRemplacementsSimule,
  klythiSettings,
  reglagesSimules,
  settings,
  summaryTemplates,
} from "./reglages";
import * as reunions from "./reunions";
import { accorder, lireAutorisations } from "./autorisations";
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
  getMacosPermissions: () => lireAutorisations(),
  requestMacosPermission: (args) => accorder(args.permission as MacPermission),
  openMacosPrivacySettings: (args) =>
    accorder(args.permission as MacPermission),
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
  importReplacements: () => importerRemplacementsSimule(),
  exportReplacements: () => (settings.text_replacements ?? []).length,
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
  getKlythiSettings: () => klythiSettings,
  setKlythiSettings: (args) => {
    Object.assign(klythiSettings, args.settings);
    return klythiSettings;
  },
  listSummaryTemplates: () => summaryTemplates,
  getTextModelStatus: () => ({
    ...textModelStatus,
    source: klythiSettings.text_model.source,
    ...(klythiSettings.text_model.source === "apple"
      ? { model: "Apple Intelligence" }
      : {}),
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
  listLibrary: (a) => transcriptions.listLibrary(a.query as never),
  listLibraryTags: () => transcriptions.listLibraryTags(),
  // A project of the Meetings fixtures answers from them, any other from the
  // Transcriptions fixtures: one entry per command, two sets of data.
  openProject: (a) =>
    reunions.connait(a.id as string)
      ? reunions.ouvrirProjet(a.id as string)
      : transcriptions.openProject(a.id as string),
  closeProject: (a) =>
    reunions.connait(a.id as string)
      ? null
      : transcriptions.closeProject(a.id as string),
  editProject: (a) => transcriptions.editProject(a.id as string, a.op as never),
  undoProject: (a) => transcriptions.undoProject(a.id as string),
  setProjectTags: (a) =>
    transcriptions.setProjectTags(a.id as string, a.tags as string[]),
  revealProjectSource: (a) =>
    reunions.connait(a.id as string)
      ? null
      : transcriptions.revealProjectSource(a.id as string),
  renameMeeting: (a) =>
    reunions.connait(a.id as string)
      ? reunions.renommer(a.id as string, a.title as string)
      : transcriptions.renameMeeting(a.id as string, a.title as string),
  deleteMeeting: (a) =>
    reunions.connait(a.id as string)
      ? reunions.supprimer(a.id as string)
      : transcriptions.deleteMeeting(a.id as string),
  queueFiles: (a) =>
    transcriptions.queueFiles(a.paths as string[], a.asTracks as boolean),
  listFileJobs: () => transcriptions.listFileJobs(),
  cancelFileJob: (a) => transcriptions.cancelFileJob(a.id as string),
  dismissFileJob: (a) => transcriptions.dismissFileJob(a.id as string),
  exportProjectText: (a) =>
    reunions.connait(a.id as string)
      ? reunions.texteExporte(a.id as string)
      : transcriptions.exportProjectText(
          a.id as string,
          a.format as never,
          a.options as never,
        ),
  exportProject: (a) =>
    reunions.connait(a.id as string)
      ? (a.path as string)
      : transcriptions.exportProject(
          a.id as string,
          a.format as never,
          a.path as string,
        ),
  exportProjectBeside: (a) =>
    transcriptions.exportProject(
      a.id as string,
      a.format as never,
      a.path as string,
    ),
  exportFileName: (a) =>
    reunions.connait(a.id as string)
      ? reunions.nomDeFichier(a.id as string, a.format as string)
      : transcriptions.exportFileName(
          a.id as string,
          a.format as never,
          a.withWords as boolean,
        ),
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
  openMeetingRecordingsFolder: ok,
  retryMeetingJob: ok,
  dismissMeetingJob: () => undefined,

  // Fenêtres (HUD, pastille, carnet, panneau)
  getHudState: hudState,
  getEngineState: engineState,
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
  // The system pickers: a fixed answer, `?dialogue=annule` for a cancelled one.
  "plugin:dialog|open": (a) =>
    location.search.includes("dialogue=annule")
      ? null
      : // The plugin answers one path to a single pick, a list to several.
        (a.options as { multiple?: boolean; directory?: boolean } | undefined)
            ?.multiple === false &&
          !(a.options as { directory?: boolean }).directory
        ? "/media/dictionnaire.csv"
        : ["/media/essai-un.m4a", "/media/essai-deux.wav"],
  "plugin:dialog|save": (a) =>
    location.search.includes("dialogue=annule")
      ? null
      : `/exports/${String(
          (a.options && (a.options as { defaultPath?: string }).defaultPath) ||
            "export.txt",
        )
          .split("/")
          .pop()}`,
  "plugin:macos-permissions|check_accessibility_permission": () => true,
  "plugin:macos-permissions|check_microphone_permission": () => true,
};
