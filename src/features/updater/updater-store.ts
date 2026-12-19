import { create } from "zustand";
import type { DownloadEvent, Update } from "@tauri-apps/plugin-updater";

import { api } from "@/lib/api";
import { strings } from "@/lib/strings";

export type UpdaterStatus =
  | "idle"
  | "checking"
  | "available"
  | "upToDate"
  | "downloading"
  | "installing"
  | "error";

export type AppUpdaterState = {
  status: UpdaterStatus;
  currentVersion: string | null;
  availableVersion: string | null;
  releaseNotes: string | null;
  releaseDate: string | null;
  downloadedBytes: number;
  totalBytes: number | null;
  progress: number | null;
  error: string | null;
  dismissedVersion: string | null;
  loadCurrentVersion: () => Promise<void>;
  checkForUpdates: (options?: { silent?: boolean }) => Promise<void>;
  downloadAndInstall: () => Promise<void>;
  dismissBanner: () => void;
  reset: () => void;
};

let pendingUpdate: Update | null = null;

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function closePendingUpdate(): void {
  const current = pendingUpdate;
  pendingUpdate = null;
  if (current) {
    void current.close().catch(() => undefined);
  }
}

function formatUpdaterError(cause: unknown, fallback: string): string {
  const raw =
    cause instanceof Error
      ? cause.message
      : typeof cause === "string"
        ? cause
        : "";
  const lower = raw.toLowerCase();
  if (
    lower.includes("404") ||
    lower.includes("not found") ||
    lower.includes("could not fetch a valid release json")
  ) {
    return strings.updater.noReleaseYet;
  }
  return raw.trim() || fallback;
}

const initialState = {
  status: "idle" as UpdaterStatus,
  currentVersion: null as string | null,
  availableVersion: null as string | null,
  releaseNotes: null as string | null,
  releaseDate: null as string | null,
  downloadedBytes: 0,
  totalBytes: null as number | null,
  progress: null as number | null,
  error: null as string | null,
  dismissedVersion: null as string | null,
};

export const useAppUpdaterStore = create<AppUpdaterState>((set, get) => ({
  ...initialState,

  loadCurrentVersion: async () => {
    if (!isTauriRuntime() || get().currentVersion) return;
    try {
      const version = await api.appVersion();
      set({ currentVersion: version });
    } catch {
      // Ignorado fuera de Tauri o si aún no responde.
    }
  },

  checkForUpdates: async (options) => {
    const silent = options?.silent ?? false;
    const { status } = get();
    if (
      status === "checking" ||
      status === "downloading" ||
      status === "installing"
    ) {
      return;
    }
    if (!isTauriRuntime()) {
      if (!silent) {
        set({ status: "upToDate", error: null });
      }
      return;
    }

    if (!silent) {
      set({ status: "checking", error: null });
    } else {
      set({ status: "checking" });
    }

    try {
      const { check } = await import("@tauri-apps/plugin-updater");
      const update = await check();
      closePendingUpdate();

      if (update) {
        pendingUpdate = update;
        set((state) => ({
          status: "available",
          currentVersion: update.currentVersion || state.currentVersion,
          availableVersion: update.version,
          releaseNotes: update.body?.trim() || null,
          releaseDate: update.date ?? null,
          downloadedBytes: 0,
          totalBytes: null,
          progress: null,
          error: null,
          dismissedVersion:
            state.dismissedVersion === update.version
              ? state.dismissedVersion
              : null,
        }));
      } else {
        set({
          status: silent ? "idle" : "upToDate",
          availableVersion: null,
          releaseNotes: null,
          releaseDate: null,
          error: null,
        });
      }
    } catch (cause) {
      if (silent) {
        set({ status: "idle" });
      } else {
        set({
          status: "error",
          error: formatUpdaterError(cause, strings.updater.checkFailed),
        });
      }
    }
  },

  downloadAndInstall: async () => {
    const { status } = get();
    if (status === "downloading" || status === "installing") return;
    if (!isTauriRuntime()) return;

    set({
      status: "downloading",
      downloadedBytes: 0,
      totalBytes: null,
      progress: 0,
      error: null,
    });

    try {
      let update = pendingUpdate;
      if (!update) {
        const { check } = await import("@tauri-apps/plugin-updater");
        update = await check();
        pendingUpdate = update;
      }

      if (!update) {
        set({
          status: "upToDate",
          availableVersion: null,
          releaseNotes: null,
          releaseDate: null,
          progress: null,
        });
        return;
      }

      let downloaded = 0;
      let total: number | null = null;

      await update.downloadAndInstall((event: DownloadEvent) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? null;
          downloaded = 0;
          set({
            status: "downloading",
            downloadedBytes: 0,
            totalBytes: total,
            progress: total && total > 0 ? 0 : null,
          });
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          const pct =
            total && total > 0
              ? Math.min(100, Math.round((downloaded / total) * 100))
              : null;
          set({
            downloadedBytes: downloaded,
            progress: pct,
          });
        } else if (event.event === "Finished") {
          set({
            status: "installing",
            progress: 100,
          });
        }
      });

      closePendingUpdate();
      set({ status: "installing", progress: 100 });

      const { relaunch } = await import("@tauri-apps/plugin-process");
      await relaunch();
    } catch (cause) {
      set({
        status: "error",
        error: formatUpdaterError(cause, strings.updater.installFailed),
      });
    }
  },

  dismissBanner: () =>
    set((state) => ({ dismissedVersion: state.availableVersion })),

  reset: () => {
    closePendingUpdate();
    set({ ...initialState });
  },
}));
