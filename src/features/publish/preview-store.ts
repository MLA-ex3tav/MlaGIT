import { create } from "zustand";

type PreviewState = {
  projectId: string | null;
  url: string | null;
  mode: "desktop" | "mobile";
  open: (projectId: string, url: string) => void;
  close: () => void;
  setMode: (mode: PreviewState["mode"]) => void;
};

export const usePreviewStore = create<PreviewState>((set) => ({
  projectId: null,
  url: null,
  mode: "desktop",
  open: (projectId, url) =>
    set((state) => ({
      projectId,
      url,
      mode: state.projectId === projectId ? state.mode : "desktop",
    })),
  close: () => set({ projectId: null, url: null, mode: "desktop" }),
  setMode: (mode) => set({ mode }),
}));
