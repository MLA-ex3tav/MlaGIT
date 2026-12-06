import { useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";

import { Button } from "@/components/ui/button";
import { ErrorState, LoadingState } from "@/components/state";
import type { Project, WorkflowRun } from "@/lib/bindings";
import { formatDateTime } from "@/lib/format";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { githubKeys, useActions } from "./hooks";

function runTone(run: WorkflowRun) {
  if (run.status !== "completed") return "text-amber-500";
  switch (run.conclusion) {
    case "success":
      return "text-emerald-500";
    case "failure":
    case "timed_out":
    case "cancelled":
      return "text-red-500";
    default:
      return "text-muted-foreground";
  }
}

export function ActionsPanel({ project }: { project: Project }) {
  const actions = useActions(project.id);
  const queryClient = useQueryClient();

  return (
    <div className="h-full overflow-auto p-4">
      <div className="mb-3 flex items-center justify-between">
        <h2 className="text-sm font-medium">{strings.github.actions}</h2>
        <Button
          size="xs"
          variant="outline"
          onClick={() =>
            void queryClient.invalidateQueries({
              queryKey: githubKeys.actions(project.id),
            })
          }
        >
          {strings.github.refresh}
        </Button>
      </div>

      {actions.isLoading ? <LoadingState /> : null}
      {actions.isError ? (
        <ErrorState
          error={actions.error}
          onRetry={() => void actions.refetch()}
          className="mb-3"
        />
      ) : null}

      {actions.data && actions.data.length === 0 ? (
        <p className="text-sm text-muted-foreground">
          {strings.github.noActions}
        </p>
      ) : null}

      <ul className="space-y-1">
        {actions.data?.map((run) => (
          <li
            key={run.id}
            className="flex flex-wrap items-center gap-2 rounded-md border px-3 py-2"
          >
            <span
              className={cn("size-2 rounded-full bg-current", runTone(run))}
            />
            <span className="min-w-0 flex-1 truncate text-sm">
              {run.title}
            </span>
            <span className="text-xs text-muted-foreground">
              {run.name} · {run.branch ?? "—"} · {run.event} ·{" "}
              {formatDateTime(run.createdAt)}
            </span>
            <span className={cn("text-xs", runTone(run))}>
              {run.conclusion ?? run.status} · #{run.number}
            </span>
            <Button
              size="xs"
              variant="ghost"
              onClick={() => void openUrl(run.url)}
            >
              {strings.github.open}
            </Button>
          </li>
        ))}
      </ul>
    </div>
  );
}
