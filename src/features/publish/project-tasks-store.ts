import type { QueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import { create } from "zustand";

import { api, toAppError } from "@/lib/api";
import type {
  BuildResult,
  Project,
  ProviderDeployResult,
  ProviderId,
  PublishedRelease,
  PublishProgress,
  ReleasePreview,
} from "@/lib/bindings";
import { providerLabels } from "@/lib/format";
import { strings } from "@/lib/strings";
import { cleanVersion } from "@/lib/version";

const PUBLISH_PROGRESS_EVENT = "publish://progress";

export type ProjectTaskKind = "build" | "buildAndPublish" | "release" | "deploy";

export type ActiveProjectTask = {
  kind: ProjectTaskKind;
  label: string;
  stage: string;
  detail?: string | null;
  percent: number;
  startedAt: number;
  target?: string;
  tag?: string;
  providerId?: ProviderId;
};

export type ProjectTaskBadge = {
  status: "running" | "done" | "error";
  label: string;
};

export type DockProjectTask = {
  projectId: string;
  projectName: string;
  kind: ProjectTaskKind;
  status: "running" | "done" | "error";
  label: string;
  stage: string;
  detail: string | null;
  percent: number;
  startedAt: number;
  finishedAt: number | null;
  error: string | null;
};

export type ProjectTaskEntry = {
  active: ActiveProjectTask | null;
  badge: ProjectTaskBadge | null;
  dock: DockProjectTask | null;
  lines: string[];
  buildResult: BuildResult | null;
  lastBuiltVersion: string | null;
  release: PublishedRelease | null;
  publishedTag: string | null;
  deployResult: ProviderDeployResult | null;
  deploySubmittedAt: number;
  pendingPublish: ReleasePreview | null;
};

export type ConsoleTab = "output" | "terminal";

export type ConsoleState = {
  open: boolean;
  projectId: string | null;
  projectName: string | null;
  tab: ConsoleTab;
};

const emptyEntry = (): ProjectTaskEntry => ({
  active: null,
  badge: null,
  dock: null,
  lines: [],
  buildResult: null,
  lastBuiltVersion: null,
  release: null,
  publishedTag: null,
  deployResult: null,
  deploySubmittedAt: 0,
  pendingPublish: null,
});

type RunBuildArgs = {
  project: Project;
  target: string;
  publishAfter: boolean;
  buildCommand?: string | null;
  infoVersion?: string | null;
  tagPrefix: string;
  queryClient: QueryClient;
  kind?: string | null;
};

type RunReleaseArgs = {
  project: Project;
  tag: string;
  queryClient: QueryClient;
  kind?: string | null;
};

type RunDeployArgs = {
  project: Project;
  providerId: ProviderId;
  queryClient: QueryClient;
};

type ProjectTasksStore = {
  tasks: Record<string, ProjectTaskEntry>;
  console: ConsoleState;
  patch: (projectId: string, updater: (prev: ProjectTaskEntry) => ProjectTaskEntry) => void;
  applyPublishProgress: (progress: PublishProgress) => void;
  setPendingPublish: (projectId: string, preview: ReleasePreview | null) => void;
  openConsole: (projectId: string, projectName: string, tab?: ConsoleTab) => void;
  setConsoleTab: (tab: ConsoleTab) => void;
  closeConsole: () => void;
  dismissDock: (projectId: string) => void;
  dismissFinishedDock: () => void;
  runBuild: (args: RunBuildArgs) => Promise<void>;
  runRelease: (args: RunReleaseArgs) => Promise<void>;
  runDeploy: (args: RunDeployArgs) => Promise<void>;
  reset: () => void;
};

export const useProjectTasksStore = create<ProjectTasksStore>((set, get) => ({
  tasks: {},
  console: { open: false, projectId: null, projectName: null, tab: "output" },

  openConsole: (projectId, projectName, tab = "output") =>
    set({ console: { open: true, projectId, projectName, tab } }),

  setConsoleTab: (tab) =>
    set((state) => ({ console: { ...state.console, tab } })),

  closeConsole: () =>
    set((state) => ({ console: { ...state.console, open: false } })),

  patch: (projectId, updater) =>
    set((state) => ({
      tasks: {
        ...state.tasks,
        [projectId]: updater(state.tasks[projectId] ?? emptyEntry()),
      },
    })),

  applyPublishProgress: (progress) => {
    const entry = get().tasks[progress.projectId];
    if (!entry?.active) return;
    const isCombinedBuild =
      entry.active.kind === "buildAndPublish" && progress.kind === "build";
    const scaledPercent = isCombinedBuild
      ? Math.round((Math.max(0, Math.min(100, progress.percent)) * 90) / 100)
      : Math.max(0, Math.min(100, Math.round(progress.percent)));
    const nextPercent = Math.max(entry.active.percent, scaledPercent);

    get().patch(progress.projectId, (prev) => {
      if (!prev.active) return prev;
      const stageLine = progress.detail
        ? `${progress.stage} · ${progress.detail}`
        : progress.stage;
      const lines =
        progress.kind === "build" && stageLine
          ? prev.lines[prev.lines.length - 1] === stageLine
            ? prev.lines
            : [...prev.lines, stageLine].slice(-200)
          : prev.lines;
      return {
        ...prev,
        lines,
        active: {
          ...prev.active,
          percent: nextPercent,
          stage: progress.stage,
          detail: progress.detail ?? prev.active.detail,
        },
        dock: prev.dock
          ? {
              ...prev.dock,
              percent: nextPercent,
              stage: progress.stage,
              detail: progress.detail ?? prev.dock.detail,
            }
          : prev.dock,
      };
    });
  },

  setPendingPublish: (projectId, preview) =>
    get().patch(projectId, (prev) => ({ ...prev, pendingPublish: preview })),

  dismissDock: (projectId) =>
    get().patch(projectId, (prev) =>
      prev.dock?.status === "running" ? prev : { ...prev, dock: null },
    ),

  dismissFinishedDock: () =>
    set((state) => {
      const next: Record<string, ProjectTaskEntry> = {};
      for (const [id, entry] of Object.entries(state.tasks)) {
        next[id] =
          entry.dock && entry.dock.status !== "running"
            ? { ...entry, dock: null }
            : entry;
      }
      return { tasks: next };
    }),

  runBuild: async ({
    project,
    target,
    publishAfter,
    buildCommand,
    infoVersion,
    tagPrefix,
    queryClient,
    kind: targetKind,
  }) => {
    const cleanedTarget = cleanVersion(target);
    const versionSuffix = cleanedTarget ? ` v${cleanedTarget}` : "";
    const kind: ProjectTaskKind = publishAfter ? "buildAndPublish" : "build";
    const runningLabel = `${strings.publish.compiling}${versionSuffix}`;
    const startedAt = Date.now();

    get().patch(project.id, (prev) => ({
      ...prev,
      active: {
        kind,
        label: runningLabel,
        stage: "Iniciando compilación…",
        detail: buildCommand ?? null,
        percent: 2,
        startedAt,
        target,
      },
      badge: { status: "running", label: `${runningLabel}…` },
      lines: [],
      buildResult: null,
    }));
    get().openConsole(project.id, project.name, "output");

    try {
      const result = await api.publishBuild(
        project.id,
        target.trim() || undefined,
        targetKind ?? null,
      );

      if (!result.success) {
        get().patch(project.id, (prev) => ({
          ...prev,
          active: null,
          buildResult: result,
          badge: { status: "error", label: strings.publish.buildFailed },
        }));
        get().openConsole(project.id, project.name, "output");
        return;
      }

      const built =
        cleanedTarget ??
        cleanVersion(infoVersion) ??
        cleanVersion(result.artifactsDir?.split(/[\\/]/).pop());

      let preview: ReleasePreview | null = null;
      let previewError: string | null = null;
      if (publishAfter && built) {
        get().patch(project.id, (prev) => ({
          ...prev,
          active: prev.active
            ? {
                ...prev.active,
                percent: 94,
                stage: strings.publish.preparingFiles,
              }
            : null,
        }));
        try {
          preview = await api.publishReleasePreview(
            project.id,
            `${tagPrefix}${built}`,
            targetKind ?? null,
          );
        } catch (error) {
          previewError = toAppError(error).message;
        }
      }

      const doneLabel = `${strings.publish.buildOk}${built ? ` v${built}` : ""}`;
      get().patch(project.id, (prev) => ({
        ...prev,
        active: null,
        buildResult: result,
        lastBuiltVersion: built ?? prev.lastBuiltVersion,
        pendingPublish: preview ?? prev.pendingPublish,
        badge: { status: "done", label: doneLabel },
      }));
      get().openConsole(project.id, project.name, "output");

      if (previewError) toast.error(previewError);

      void queryClient.invalidateQueries({ queryKey: ["publish", project.id] });
      void queryClient.invalidateQueries({ queryKey: ["git", project.id] });
    } catch (error) {
      const message = toAppError(error).message;
      get().patch(project.id, (prev) => ({
        ...prev,
        active: null,
        badge: { status: "error", label: message },
        lines: [...prev.lines, message].slice(-200),
      }));
      get().openConsole(project.id, project.name, "output");
    }
  },

  runRelease: async ({ project, tag, queryClient, kind }) => {
    const runningLabel = `${strings.publish.publishing} ${tag}`;
    const startedAt = Date.now();

    get().patch(project.id, (prev) => ({
      ...prev,
      active: {
        kind: "release",
        label: runningLabel,
        stage: "Preparando archivos de release…",
        percent: 4,
        startedAt,
        tag,
      },
      badge: { status: "running", label: runningLabel },
      dock: {
        projectId: project.id,
        projectName: project.name,
        kind: "release",
        status: "running",
        label: runningLabel,
        stage: "Preparando archivos de release…",
        detail: tag,
        percent: 4,
        startedAt,
        finishedAt: null,
        error: null,
      },
      pendingPublish: null,
    }));

    try {
      const created = await api.publishRelease(project.id, tag, kind ?? null);
      const doneLabel =
        created.uploaded.length > 0
          ? `${strings.publish.released} · ${created.uploaded.length} archivos subidos`
          : strings.publish.released;

      get().patch(project.id, (prev) => ({
        ...prev,
        active: null,
        release: created,
        publishedTag: created.release.tag,
        badge: { status: "done", label: `${strings.publish.released} ${created.release.tag}` },
        dock: prev.dock
          ? {
              ...prev.dock,
              status: "done",
              stage: doneLabel,
              percent: 100,
              finishedAt: Date.now(),
              error: null,
            }
          : null,
      }));
    } catch (error) {
      const parsed = toAppError(error);
      if (parsed.code === "OPERATION_CANCELED") {
        get().patch(project.id, (prev) => ({
          ...prev,
          active: null,
          badge: null,
          dock: null,
        }));
        toast.info(strings.publish.uploadCanceled);
      } else {
        get().patch(project.id, (prev) => ({
          ...prev,
          active: null,
          badge: { status: "error", label: parsed.message },
          dock: prev.dock
            ? {
                ...prev.dock,
                status: "error",
                stage: parsed.message,
                error: parsed.message,
                finishedAt: Date.now(),
              }
            : null,
        }));
        toast.error(parsed.message);
      }
    } finally {
      void queryClient.invalidateQueries({ queryKey: ["publish", project.id] });
      void queryClient.invalidateQueries({ queryKey: ["github"] });
      void queryClient.invalidateQueries({ queryKey: ["git", project.id] });
    }
  },

  runDeploy: async ({ project, providerId, queryClient }) => {
    const runningLabel = `${strings.publish.deploying} ${providerLabels[providerId]}`.trim();
    const submittedAt = Date.now();

    get().patch(project.id, (prev) => ({
      ...prev,
      active: {
        kind: "deploy",
        label: runningLabel,
        stage: runningLabel,
        percent: 25,
        startedAt: submittedAt,
        providerId,
      },
      badge: { status: "running", label: runningLabel },
      dock: {
        projectId: project.id,
        projectName: project.name,
        kind: "deploy",
        status: "running",
        label: runningLabel,
        stage: runningLabel,
        detail: providerLabels[providerId],
        percent: 25,
        startedAt: submittedAt,
        finishedAt: null,
        error: null,
      },
      deployResult: null,
      deploySubmittedAt: submittedAt,
    }));

    try {
      const result = await api.providersDeploy(project.id, providerId);
      get().patch(project.id, (prev) => ({
        ...prev,
        active: null,
        deployResult: result,
        badge: { status: "done", label: result.message },
        dock: prev.dock
          ? {
              ...prev.dock,
              status: "done",
              stage: result.message,
              percent: 100,
              finishedAt: Date.now(),
              error: null,
            }
          : null,
      }));
      if (!result.triggered) {
        toast.info(result.message);
        if (result.url) void openUrl(result.url);
      }
    } catch (error) {
      const parsed = toAppError(error);
      if (parsed.code === "OPERATION_CANCELED") {
        get().patch(project.id, (prev) => ({
          ...prev,
          active: null,
          badge: null,
          dock: null,
        }));
        toast.info(strings.publish.deployRequestCanceled);
      } else {
        get().patch(project.id, (prev) => ({
          ...prev,
          active: null,
          badge: { status: "error", label: parsed.message },
          dock: prev.dock
            ? {
                ...prev.dock,
                status: "error",
                stage: parsed.message,
                error: parsed.message,
                finishedAt: Date.now(),
              }
            : null,
        }));
        toast.error(parsed.message);
      }
    } finally {
      void queryClient.invalidateQueries({
        queryKey: ["providers", "deploys", project.id],
      });
      void queryClient.invalidateQueries({
        queryKey: ["providers", "history", project.id],
      });
    }
  },

  reset: () =>
    set({
      tasks: {},
      console: { open: false, projectId: null, projectName: null, tab: "output" },
    }),
}));

let publishProgressListener: Promise<() => void> | null = null;

export function ensurePublishProgressListener(): Promise<() => void> {
  if (publishProgressListener) return publishProgressListener;
  if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
    return Promise.resolve(() => undefined);
  }
  publishProgressListener = listen<PublishProgress>(
    PUBLISH_PROGRESS_EVENT,
    (event) => {
      useProjectTasksStore.getState().applyPublishProgress(event.payload);
    },
  ).catch(() => {
    publishProgressListener = null;
    return () => undefined;
  });
  return publishProgressListener;
}
