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
  if (run.status !== "completed") return "text-warning";
  switch (run.conclusion) {
    case "success":
      return "text-success";
    case "failure":
    case "timed_out":
    case "cancelled":
      return "text-destructive";
    default:
      return "text-muted-foreground";
  }
}

export function ActionsPanel({ project }: { project: Project }) {
  const actions = useActions(project.id);
  const queryClient = useQueryClient();

  return (
    <div className="h-full overflow-auto">
      <div className="w-full animate-enter px-6 py-6 xl:px-8">
        <div className="flex items-center justify-between gap-4 pb-1">
          <span className="font-mono text-[11px] tabular-nums text-muted-foreground">
            {actions.data
              ? `${actions.data.length} ${actions.data.length === 1 ? "ejecución" : "ejecuciones"}`
              : ""}
          </span>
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

        {actions.isLoading ? <LoadingState className="py-6" /> : null}
        {actions.isError ? (
          <ErrorState
            error={actions.error}
            onRetry={() => void actions.refetch()}
            className="my-4"
          />
        ) : null}

        {actions.data && actions.data.length === 0 ? (
          <p className="py-8 text-[13px] text-muted-foreground">
            {strings.github.noActions}
          </p>
        ) : null}

        <ul className="mt-3 divide-y divide-border/70 rounded-xl border border-border bg-card px-4 empty:hidden">
          {actions.data?.map((run) => (
            <li
              key={run.id}
              className="flex flex-wrap items-center gap-2 py-3"
            >
              <span
                className={cn("size-2 rounded-full bg-current", runTone(run))}
              />
              <span className="min-w-0 flex-1 truncate text-[12.5px]">
                {run.title}
              </span>
              <span className="font-mono text-[10.5px] text-muted-foreground">
                {run.name} · {run.branch ?? "—"} · {run.event} ·{" "}
                {formatDateTime(run.createdAt)}
              </span>
              <span className={cn("text-[11px]", runTone(run))}>
                {run.conclusion ?? run.status} · #{run.number}
              </span>
              <Button
                size="xs"
                variant="ghost"
                className="text-muted-foreground hover:text-foreground"
                onClick={() => void openUrl(run.url)}
              >
                {strings.github.open}
              </Button>
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}
