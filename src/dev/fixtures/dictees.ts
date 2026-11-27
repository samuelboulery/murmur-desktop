import type { HistoryEntry } from "@/bindings";

const now = Date.UTC(2026, 10, 27, 10, 0, 0) / 1000;

const entry = (
  id: number,
  minutesAgo: number,
  text: string,
  saved = false,
): HistoryEntry => ({
  id,
  file_name: `dictee-${id}.wav`,
  timestamp: now - minutesAgo * 60,
  saved,
  title: "",
  transcription_text: text,
  post_processed_text: null,
  post_process_prompt: null,
  post_process_requested: false,
  source_name: null,
  language: "fr",
  language_source: null,
});

/** Invented, neutral sentences: never a real dictation. */
export const history: HistoryEntry[] = [
  entry(3, 4, "Penser à arroser les plantes du bureau avant vendredi."),
  entry(2, 52, "La réunion de suivi est déplacée à quatorze heures.", true),
  entry(1, 60 * 26, "Liste de courses : pain, tomates, café, papier."),
];
