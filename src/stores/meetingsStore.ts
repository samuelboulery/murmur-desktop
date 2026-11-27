import { create } from "zustand";
import { commands, events, type MeetingsState } from "@/bindings";

// murmur: the meetings in motion (the one being recorded, those being
// transcribed or summarized) and a counter that grows when the library changes.
interface MeetingsStore {
  state: MeetingsState;
  initialized: boolean;
  initialize: () => Promise<void>;
}

export const useMeetingsStore = create<MeetingsStore>()((set, get) => ({
  state: { recording: null, jobs: [], revision: 0 },
  initialized: false,

  initialize: async () => {
    if (get().initialized) return;
    set({ initialized: true });
    await events.meetingsState.listen(({ payload }) => set({ state: payload }));
    set({ state: await commands.getMeetingsState() });
  },
}));
