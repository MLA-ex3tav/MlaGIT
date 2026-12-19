import type { QueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { toast } from "sonner";
import { create } from "zustand";

import { api, toAppError } from "@/lib/api";
import type { DependencyUpdateProgress } from "@/lib/bindings";
import { strings } from "@/lib/strings";

const labels = strings.dependencies;
const PROGRESS_EVENT = "dependencies://progress";

export type DependencyJobMode = "single" | "all";
export type DependencyJobStatus = "running" | "done" | "error";

export type DependencyJob = {
  projectId: string;
  projectName: string;
  mode: DependencyJobMode;
  status: DependencyJobStatus;
  startedAt: number;
  finishedAt: number | null;
  error: string | null;
  progress: DependencyUpdateProgress;
};

type PlannedDependency = { name: string; version: string };

type RunBase = {
  projectId: string;
  projectName: string;
  queryClient: QueryClient;
};

type RunUpdateArgs = RunBase & {
  name: string;
  version: string;
  changeRange: boolean;
};

type RunUpdateAllArgs = RunBase & {
  planned: PlannedDependency[];
};

type DependencyJobsStore = {
  jobs: Record<string, DependencyJob>;
  expanded: boolean;
  setExpanded: (expanded: boolean) => void;
  applyProgress: (progress: DependencyUpdateProgress) => void;
  runUpdate: (args: RunUpdateArgs) => Promise<void>;
  runUpdateAll: (args: RunUpdateAllArgs) => Promise<void>;
  dismiss: (projectId: string) => void;
  dismissFinished: () => void;
  reset: () => void;
};

function initialProgress(
  projectId: string,
  planned: PlannedDependency[],
  detail: string,
): DependencyUpdateProgress {
  return {
    projectId,
    percent: 0,
    phase: "checking",
    total: planned.length,
    completed: 0,
    currentPackage: planned[0]?.name ?? null,
    items: planned.map((item) => ({
      name: item.name,
      version: item.version,
      status: "pending",
      percent: 0,
      detail,
    })),
  };
}

export const useDependencyJobsStore = create<DependencyJobsStore>((set, get) => {
  const patchJob = (
    projectId: string,
    updater: (job: DependencyJob) => DependencyJob,
  ) =>
    set((state) => {
      const job = state.jobs[projectId];
      if (!job) return state;
      return {
        jobs: { ...state.jobs, [projectId]: updater(job) },
      };
    });

  const finish = (
    projectId: string,
    status: DependencyJobStatus,
    error: string | null,
  ) =>
    patchJob(projectId, (job) => ({
      ...job,
      status,
      error,
      finishedAt: Date.now(),
      progress:
        status === "done"
          ? {
              ...job.progress,
              percent: 100,
              phase: "done",
              completed: job.progress.total,
              currentPackage: null,
            }
          : job.progress,
    }));

  const invalidateProject = (projectId: string, queryClient: QueryClient) => {
    void queryClient.invalidateQueries({ queryKey: ["git", projectId] });
    void queryClient.invalidateQueries({ queryKey: ["publish", projectId] });
  };

  const start = (
    projectId: string,
    projectName: string,
    mode: DependencyJobMode,
    progress: DependencyUpdateProgress,
  ) =>
    set((state) => ({
      jobs: {
        ...state.jobs,
        [projectId]: {
          projectId,
          projectName,
          mode,
          status: "running",
          startedAt: Date.now(),
          finishedAt: null,
          error: null,
          progress,
        },
      },
    }));

  return {
    jobs: {},
    expanded: false,
    setExpanded: (expanded) => set({ expanded }),
    applyProgress: (progress) => {
      const job = get().jobs[progress.projectId];
      if (!job || job.status !== "running") return;
      patchJob(progress.projectId, (current) => ({
        ...current,
        progress,
      }));
    },

    runUpdate: async ({
      projectId,
      projectName,
      queryClient,
      name,
      version,
      changeRange,
    }) => {
      if (get().jobs[projectId]?.status === "running") return;
      start(
        projectId,
        projectName,
        "single",
        initialProgress(
          projectId,
          [{ name, version }],
          labels.dockPreparing,
        ),
      );
      try {
        const next = await api.updateProjectDependency(
          projectId,
          name,
          version,
          changeRange,
        );
        queryClient.setQueryData(["dependencies", projectId], next);
        finish(projectId, "done", null);
        invalidateProject(projectId, queryClient);
      } catch (error) {
        const message = toAppError(error).message;
        finish(projectId, "error", message);
        toast.error(message);
        void queryClient.invalidateQueries({
          queryKey: ["dependencies", projectId],
        });
      }
    },

    runUpdateAll: async ({
      projectId,
      projectName,
      queryClient,
      planned,
    }) => {
      if (get().jobs[projectId]?.status === "running") return;
      if (planned.length === 0) return;
      start(
        projectId,
        projectName,
        "all",
        initialProgress(projectId, planned, labels.dockWaiting),
      );
      try {
        const next = await api.updateAllProjectDependencies(projectId);
        queryClient.setQueryData(["dependencies", projectId], next);
        finish(projectId, "done", null);
        invalidateProject(projectId, queryClient);
      } catch (error) {
        const message = toAppError(error).message;
        finish(projectId, "error", message);
        toast.error(message);
        void queryClient.invalidateQueries({
          queryKey: ["dependencies", projectId],
        });
      }
    },

    dismiss: (projectId) =>
      set((state) => {
        const job = state.jobs[projectId];
        if (!job || job.status === "running") return state;
        const jobs = { ...state.jobs };
        delete jobs[projectId];
        return {
          jobs,
          expanded: Object.keys(jobs).length === 0 ? false : state.expanded,
        };
      }),

    dismissFinished: () =>
      set((state) => {
        const jobs = Object.fromEntries(
          Object.entries(state.jobs).filter(
            ([, job]) => job.status === "running",
          ),
        );
        return {
          jobs,
          expanded: Object.keys(jobs).length === 0 ? false : state.expanded,
        };
      }),

    reset: () => set({ jobs: {}, expanded: false }),
  };
});

let progressListener: Promise<() => void> | null = null;

/// Subscribes once to the Rust progress events so jobs keep updating no
/// matter which project or tab is visible.
export function ensureDependencyProgressListener(): Promise<() => void> {
  if (progressListener) return progressListener;
  if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
    return Promise.resolve(() => undefined);
  }
  progressListener = listen<DependencyUpdateProgress>(
    PROGRESS_EVENT,
    (event) => {
      useDependencyJobsStore.getState().applyProgress(event.payload);
    },
  ).catch(() => {
    progressListener = null;
    return () => undefined;
  });
  return progressListener;
}
