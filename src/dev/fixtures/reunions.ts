import type { MeetingListItem, MeetingsState } from "@/bindings";

/** Invented, neutral meetings: never a real title or a real person. */
export const meetings: MeetingListItem[] = [
  {
    id: "2026-11-26-point-hebdo",
    title: "Point hebdomadaire",
    started_at: "2026-11-26T09:30:00Z",
    duration_secs: 1860,
    has_summary: true,
    actions_left: 2,
  },
  {
    id: "2026-11-24-atelier",
    title: "Atelier de cadrage",
    started_at: "2026-11-24T14:00:00Z",
    duration_secs: 3420,
    has_summary: false,
    actions_left: 0,
  },
];

export const meetingsState: MeetingsState = {
  recording: null,
  jobs: [],
  revision: 1,
};
