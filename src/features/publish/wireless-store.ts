import { create } from "zustand";

import type { WirelessSessionStatus } from "@/lib/bindings";

export type WirelessMode = "web" | "mobile";

export type ActiveWirelessSession = {
  projectId: string;
  projectName: string;
  mode: WirelessMode;
  session: WirelessSessionStatus;
};

type WirelessStore = {
  sessions: Record<string, ActiveWirelessSession>;
  openRequest: string | null;
  setSession: (
    projectId: string,
    projectName: string,
    mode: WirelessMode,
    session: WirelessSessionStatus,
  ) => void;
  updateSession: (projectId: string, session: WirelessSessionStatus) => void;
  clearSession: (projectId: string) => void;
  requestOpen: (projectId: string) => void;
  consumeOpen: (projectId: string) => void;
  reset: () => void;
};

export const useWirelessStore = create<WirelessStore>((set) => ({
  sessions: {},
  openRequest: null,
  setSession: (projectId, projectName, mode, session) =>
    set((state) => ({
      sessions: {
        ...state.sessions,
        [projectId]: { projectId, projectName, mode, session },
      },
    })),
  updateSession: (projectId, session) =>
    set((state) => {
      const current = state.sessions[projectId];
      if (!current) return state;
      return {
        sessions: {
          ...state.sessions,
          [projectId]: { ...current, session },
        },
      };
    }),
  clearSession: (projectId) =>
    set((state) => {
      if (!(projectId in state.sessions)) return state;
      const sessions = { ...state.sessions };
      delete sessions[projectId];
      return { sessions };
    }),
  requestOpen: (projectId) => set({ openRequest: projectId }),
  consumeOpen: (projectId) =>
    set((state) =>
      state.openRequest === projectId ? { openRequest: null } : state,
    ),
  reset: () => set({ sessions: {}, openRequest: null }),
}));
