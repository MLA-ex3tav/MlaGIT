import { create } from "zustand";

export const DEFAULT_MOBILE_PREVIEW_WIDTH = 610;
export const MIN_MOBILE_PREVIEW_WIDTH = 320;
const MOBILE_WIDTH_KEY = "mlagit.preview.mobileWidth";
const MODE_KEY = "mlagit.preview.mode";

function loadMode(): PreviewState["mode"] {
  try {
    return window.localStorage.getItem(MODE_KEY) === "mobile" ? "mobile" : "desktop";
  } catch {
    return "desktop";
  }
}

function loadMobileWidth(): number {
  try {
    const raw = window.localStorage.getItem(MOBILE_WIDTH_KEY);
    const parsed = raw ? Number(raw) : NaN;
    if (Number.isFinite(parsed) && parsed >= MIN_MOBILE_PREVIEW_WIDTH) {
      return Math.round(parsed);
    }
  } catch {
    /* sin almacenamiento */
  }
  return DEFAULT_MOBILE_PREVIEW_WIDTH;
}

export function clampMobilePreviewWidth(width: number): number {
  return Math.max(
    MIN_MOBILE_PREVIEW_WIDTH,
    Math.min(2400, Math.round(width)),
  );
}

type PreviewState = {
  projectId: string | null;
  url: string | null;
  mode: "desktop" | "mobile";
  mobileWidth: number;
  open: (projectId: string, url: string) => void;
  close: () => void;
  setMode: (mode: PreviewState["mode"]) => void;
  setUrl: (url: string) => void;
  setMobileWidth: (width: number) => void;
};

export const usePreviewStore = create<PreviewState>((set) => ({
  projectId: null,
  url: null,
  mode: loadMode(),
  mobileWidth: loadMobileWidth(),
  open: (projectId, url) => set({ projectId, url }),
  close: () => set({ projectId: null, url: null }),
  setMode: (mode) => {
    try {
      window.localStorage.setItem(MODE_KEY, mode);
    } catch {
      // Conservar la preferencia en memoria si el almacenamiento está bloqueado.
    }
    set({ mode });
  },
  setUrl: (url) => set({ url }),
  setMobileWidth: (width) => {
    const next = clampMobilePreviewWidth(width);
    try {
      window.localStorage.setItem(MOBILE_WIDTH_KEY, String(next));
    } catch {
      /* sin almacenamiento */
    }
    set({ mobileWidth: next });
  },
}));
