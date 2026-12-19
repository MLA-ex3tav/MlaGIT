import { useEffect, useMemo, useState } from "react";
import {
  ChevronDownIcon,
  ChevronUpIcon,
  CircleCheckIcon,
  Loader2Icon,
  TriangleAlertIcon,
  XIcon,
} from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { api, toAppError } from "@/lib/api";
import type { OperationKind } from "@/lib/bindings";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import {
  ensureDependencyProgressListener,
  useDependencyJobsStore,
  type DependencyJob,
} from "./dependency-jobs-store";
import {
  ensurePublishProgressListener,
  useProjectTasksStore,
  type DockProjectTask,
} from "./project-tasks-store";

const labels = strings.dependencies;

function statusColor(status: string) {
  if (status === "done") return "text-success";
  if (status === "error") return "text-destructive";
  if (status === "downloading" || status === "installing") return "text-foreground";
  return "text-muted-foreground";
}

function barColor(status: string) {
  if (status === "done") return "bg-success";
  if (status === "error") return "bg-destructive";
  if (status === "downloading" || status === "installing" || status === "running") {
    return "bg-primary";
  }
  return "bg-muted-foreground/30";
}

function depJobPercent(job: DependencyJob) {
  if (job.status === "done") return 100;
  return Math.max(0, Math.min(100, Math.round(job.progress.percent)));
}

function depJobSummary(job: DependencyJob) {
  if (job.status === "done") {
    return job.mode === "all" ? labels.updateAllDone : labels.updated;
  }
  if (job.status === "error") {
    return job.error || labels.dockError;
  }
  const { progress } = job;
  if (progress.phase === "checking") return labels.checkingVersions;
  if (progress.phase === "verifying") return labels.verifyingInstall;
  if (progress.currentPackage) {
    const step = Math.min(progress.completed + 1, Math.max(1, progress.total));
    return progress.total > 1
      ? `Actualizando ${progress.currentPackage} (${step}/${progress.total})`
      : `Actualizando ${progress.currentPackage}`;
  }
  return job.mode === "all" ? labels.updatingAll : labels.updating;
}

function publishTaskSummary(task: DockProjectTask) {
  if (task.status === "error") return task.error || task.stage;
  if (task.status === "done") return task.stage;
  if (task.stage && task.stage !== task.label) {
    return `${task.label} · ${task.stage}`;
  }
  return task.label;
}

type PublishDockItem = {
  key: string;
  kind: "publish";
  projectId: string;
  projectName: string;
  status: "running" | "done" | "error";
  summary: string;
  percent: number;
  startedAt: number;
  task: DockProjectTask;
};

type UnifiedDockItem =
  | {
      key: string;
      kind: "dependency";
      projectId: string;
      projectName: string;
      status: "running" | "done" | "error";
      summary: string;
      percent: number;
      startedAt: number;
      job: DependencyJob;
    }
  | PublishDockItem;

function isCancelablePublish(item: UnifiedDockItem): item is PublishDockItem {
  return (
    item.kind === "publish" &&
    item.status === "running" &&
    (item.task.kind === "release" || item.task.kind === "deploy")
  );
}

function StatusIcon({
  status,
  className,
}: {
  status: "running" | "done" | "error";
  className?: string;
}) {
  if (status === "running") {
    return (
      <Loader2Icon
        aria-hidden="true"
        className={cn("animate-spin", className)}
      />
    );
  }
  if (status === "done") {
    return <CircleCheckIcon aria-hidden="true" className={className} />;
  }
  return <TriangleAlertIcon aria-hidden="true" className={className} />;
}

export function DependencyDock() {
  const jobsMap = useDependencyJobsStore((state) => state.jobs);
  const expanded = useDependencyJobsStore((state) => state.expanded);
  const setExpanded = useDependencyJobsStore((state) => state.setExpanded);
  const dismissDep = useDependencyJobsStore((state) => state.dismiss);
  const dismissFinishedDeps = useDependencyJobsStore(
    (state) => state.dismissFinished,
  );

  const projectTasksMap = useProjectTasksStore((state) => state.tasks);
  const dismissPublish = useProjectTasksStore((state) => state.dismissDock);
  const dismissFinishedPublish = useProjectTasksStore(
    (state) => state.dismissFinishedDock,
  );
  const [cancelingKey, setCancelingKey] = useState<string | null>(null);

  useEffect(() => {
    void ensureDependencyProgressListener();
    void ensurePublishProgressListener();
  }, []);

  const items = useMemo<UnifiedDockItem[]>(() => {
    const depItems: UnifiedDockItem[] = Object.values(jobsMap).map((job) => ({
      key: `dep:${job.projectId}`,
      kind: "dependency",
      projectId: job.projectId,
      projectName: job.projectName,
      status: job.status,
      summary: depJobSummary(job),
      percent: depJobPercent(job),
      startedAt: job.startedAt,
      job,
    }));

    const pubItems: UnifiedDockItem[] = Object.values(projectTasksMap)
      .map((entry) => entry.dock)
      .filter((dock): dock is DockProjectTask => dock !== null)
      .map((task) => ({
        key: `pub:${task.projectId}`,
        kind: "publish",
        projectId: task.projectId,
        projectName: task.projectName,
        status: task.status,
        summary: publishTaskSummary(task),
        percent:
          task.status === "done"
            ? 100
            : Math.max(0, Math.min(100, Math.round(task.percent))),
        startedAt: task.startedAt,
        task,
      }));

    return [...depItems, ...pubItems].sort((a, b) => {
      if (a.status === "running" && b.status !== "running") return -1;
      if (a.status !== "running" && b.status === "running") return 1;
      return b.startedAt - a.startedAt;
    });
  }, [jobsMap, projectTasksMap]);

  if (items.length === 0) return null;

  const runningCount = items.filter((item) => item.status === "running").length;
  const finishedCount = items.length - runningCount;
  const primary = items[0];

  const dismissItem = (item: UnifiedDockItem) => {
    if (item.kind === "dependency") dismissDep(item.projectId);
    else dismissPublish(item.projectId);
  };

  const clearAllFinished = () => {
    dismissFinishedDeps();
    dismissFinishedPublish();
  };

  const cancelLabel = (item: PublishDockItem) => {
    if (cancelingKey === item.key) return strings.publish.canceling;
    return item.task.kind === "release"
      ? strings.publish.cancelUpload
      : strings.publish.cancelDeploy;
  };

  const cancelTask = async (item: PublishDockItem) => {
    const kind: OperationKind =
      item.task.kind === "release" ? "uploadRelease" : "triggerDeploy";
    setCancelingKey(item.key);
    try {
      const canceled = await api.cancelOperation(item.projectId, kind);
      if (!canceled) toast.info(strings.publish.operationFinished);
    } catch (error) {
      toast.error(toAppError(error).message);
    } finally {
      setCancelingKey((current) => (current === item.key ? null : current));
    }
  };

  return (
    <section
      aria-label={labels.dockLabel}
      className="shrink-0 border-t border-border bg-card/95 backdrop-blur"
    >
      <div className="flex items-center gap-2 px-3 py-2 sm:px-4">
        <button
          type="button"
          onClick={() => setExpanded(!expanded)}
          aria-expanded={expanded}
          aria-label={expanded ? labels.dockCollapse : labels.dockExpand}
          className="flex min-w-0 flex-1 items-center gap-3 rounded-lg px-1.5 py-1 text-left transition-colors hover:bg-accent/50 focus-visible:outline-2 focus-visible:outline-ring"
        >
          <span
            className={cn(
              "flex size-7 shrink-0 items-center justify-center rounded-md",
              primary.status === "running"
                ? "bg-primary/10 text-primary"
                : primary.status === "done"
                  ? "bg-success/10 text-success"
                  : "bg-destructive/10 text-destructive",
            )}
          >
            <StatusIcon status={primary.status} className="size-3.5" />
          </span>
          <span className="min-w-0 flex-1">
            <span className="flex items-center gap-2">
              <span className="min-w-0 truncate text-xs font-medium">
                <span className="text-muted-foreground">
                  {primary.projectName} ·{" "}
                </span>
                {primary.summary}
              </span>
              {items.length > 1 ? (
                <span className="shrink-0 rounded-full bg-muted px-1.5 text-[10px] tabular-nums text-muted-foreground">
                  +{items.length - 1}
                </span>
              ) : null}
              <span className="ml-auto shrink-0 font-mono text-[11px] tabular-nums text-muted-foreground">
                {primary.percent}%
              </span>
            </span>
            <span className="mt-1 block h-1 overflow-hidden rounded-full bg-muted">
              <span
                className={cn(
                  "block h-full rounded-full transition-[width] duration-200 ease-out motion-reduce:transition-none",
                  barColor(primary.status),
                )}
                style={{ width: `${primary.percent}%` }}
              />
            </span>
          </span>
          {expanded ? (
            <ChevronDownIcon
              aria-hidden="true"
              className="size-4 shrink-0 text-muted-foreground"
            />
          ) : (
            <ChevronUpIcon
              aria-hidden="true"
              className="size-4 shrink-0 text-muted-foreground"
            />
          )}
        </button>
        {!expanded && isCancelablePublish(primary) ? (
          <Button
            size="icon-xs"
            variant="ghost"
            className="text-muted-foreground hover:text-foreground"
            aria-label={cancelLabel(primary)}
            title={cancelLabel(primary)}
            disabled={cancelingKey === primary.key}
            onClick={() => void cancelTask(primary)}
          >
            <XIcon aria-hidden="true" />
          </Button>
        ) : primary.status !== "running" ? (
          <Button
            size="icon-xs"
            variant="ghost"
            className="text-muted-foreground hover:text-foreground"
            aria-label={labels.dockDismiss}
            title={labels.dockDismiss}
            onClick={() => dismissItem(primary)}
          >
            <XIcon aria-hidden="true" />
          </Button>
        ) : null}
      </div>

      {expanded ? (
        <div className="max-h-72 overflow-y-auto border-t border-border/70 px-4 py-3">
          {finishedCount > 0 ? (
            <div className="mb-2 flex justify-end">
              <Button
                size="xs"
                variant="ghost"
                className="text-muted-foreground hover:text-foreground"
                onClick={clearAllFinished}
              >
                {labels.dockClearFinished}
              </Button>
            </div>
          ) : null}
          <ul className="space-y-4">
            {items.map((item) => (
              <li key={item.key} className="space-y-2">
                <div className="flex items-center justify-between gap-3">
                  <span className="flex min-w-0 items-center gap-2 text-xs font-medium">
                    <StatusIcon
                      status={item.status}
                      className={cn(
                        "size-3.5 shrink-0",
                        item.status === "running"
                          ? "text-primary"
                          : item.status === "done"
                            ? "text-success"
                            : "text-destructive",
                      )}
                    />
                    <span className="truncate">{item.projectName}</span>
                  </span>
                  <span className="flex shrink-0 items-center gap-2 text-[11px] text-muted-foreground">
                    <span className="max-w-64 truncate">{item.summary}</span>
                    <span className="font-mono tabular-nums">
                      {item.percent}%
                    </span>
                    {isCancelablePublish(item) ? (
                      <Button
                        size="icon-xs"
                        variant="ghost"
                        className="text-muted-foreground hover:text-foreground"
                        aria-label={cancelLabel(item)}
                        title={cancelLabel(item)}
                        disabled={cancelingKey === item.key}
                        onClick={() => void cancelTask(item)}
                      >
                        <XIcon aria-hidden="true" className="size-3.5" />
                      </Button>
                    ) : item.status !== "running" ? (
                      <button
                        type="button"
                        aria-label={`${labels.dockDismiss} ${item.projectName}`}
                        title={labels.dockDismiss}
                        onClick={() => dismissItem(item)}
                        className="rounded-sm p-0.5 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring"
                      >
                        <XIcon aria-hidden="true" className="size-3.5" />
                      </button>
                    ) : null}
                  </span>
                </div>

                {item.kind === "publish" ? (
                  <div className="space-y-1">
                    {item.task.detail ? (
                      <p className="truncate font-mono text-[10.5px] text-muted-foreground">
                        {item.task.detail}
                      </p>
                    ) : null}
                    {item.status === "error" && item.task.error ? (
                      <p className="text-[11px] text-destructive">
                        {item.task.error}
                      </p>
                    ) : null}
                    <div className="h-1.5 overflow-hidden rounded-full bg-muted">
                      <div
                        className={cn(
                          "h-full rounded-full transition-[width] duration-200 ease-out motion-reduce:transition-none",
                          barColor(item.status),
                        )}
                        style={{ width: `${item.percent}%` }}
                      />
                    </div>
                  </div>
                ) : (
                  <>
                    {item.status === "error" && item.job.error ? (
                      <p className="text-[11px] text-destructive">
                        {item.job.error}
                      </p>
                    ) : null}
                    {item.job.progress.items.length > 0 ? (
                      <ul
                        aria-label={labels.progressPerDependency}
                        className="space-y-2"
                      >
                        {item.job.progress.items.map((dep) => (
                          <li
                            key={`${dep.name}@${dep.version}`}
                            className="space-y-1"
                          >
                            <div className="flex items-center justify-between gap-2 text-[11px]">
                              <span className="min-w-0 truncate font-mono font-medium">
                                {dep.name}
                                <span className="ml-1.5 font-normal text-muted-foreground">
                                  → {dep.version}
                                </span>
                              </span>
                              <span
                                className={cn(
                                  "shrink-0 font-mono text-[10.5px] tabular-nums",
                                  statusColor(dep.status),
                                )}
                              >
                                {dep.detail ? `${dep.detail} · ` : ""}
                                {dep.percent}%
                              </span>
                            </div>
                            <div className="h-1 overflow-hidden rounded-full bg-muted">
                              <div
                                className={cn(
                                  "h-full rounded-full transition-[width] duration-200 ease-out motion-reduce:transition-none",
                                  barColor(dep.status),
                                )}
                                style={{
                                  width: `${Math.max(0, Math.min(100, dep.percent))}%`,
                                }}
                              />
                            </div>
                          </li>
                        ))}
                      </ul>
                    ) : null}
                  </>
                )}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </section>
  );
}
