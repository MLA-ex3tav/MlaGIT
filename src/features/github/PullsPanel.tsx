import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";

import { Button } from "@/components/ui/button";
import { ErrorState, LoadingState } from "@/components/state";
import type { CheckRun, Project } from "@/lib/bindings";
import { formatDateTime } from "@/lib/format";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { CreatePullDialog } from "./CreatePullDialog";
import { usePullDetail, usePulls } from "./hooks";

function checkTone(check: CheckRun) {
  if (check.status !== "completed") return "text-warning";
  switch (check.conclusion) {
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

export function PullsPanel({ project }: { project: Project }) {
  const [state, setState] = useState<"open" | "closed">("open");
  const pulls = usePulls(project.id, state);
  const [selected, setSelected] = useState<number | null>(null);
  const [createOpen, setCreateOpen] = useState(false);
  const detail = usePullDetail(project.id, selected);

  useEffect(() => {
    if (!pulls.data) return;
    if (pulls.data.length === 0) {
      setSelected(null);
      return;
    }
    if (!selected || !pulls.data.some((pull) => pull.number === selected)) {
      setSelected(pulls.data[0].number);
    }
  }, [pulls.data, selected]);

  return (
    <div className="grid h-full grid-cols-[320px_1fr] overflow-hidden">
      <aside className="flex flex-col overflow-hidden border-r border-border/70 bg-card/50">
        <div className="flex items-center gap-1 border-b border-border/70 p-2">
          {(["open", "closed"] as const).map((value) => (
            <Button
              key={value}
              size="xs"
              variant={state === value ? "secondary" : "ghost"}
              onClick={() => setState(value)}
            >
              {value === "open"
                ? strings.github.openState
                : strings.github.closedState}
            </Button>
          ))}
          <Button
            size="xs"
            className="ml-auto"
            onClick={() => setCreateOpen(true)}
          >
            {strings.github.newPull}
          </Button>
        </div>

        <div className="flex-1 overflow-auto p-2">
          {pulls.isLoading ? <LoadingState className="p-2" /> : null}
          {pulls.isError ? (
            <ErrorState
              error={pulls.error}
              onRetry={() => void pulls.refetch()}
              className="m-2"
            />
          ) : null}
          {pulls.data && pulls.data.length === 0 ? (
            <p className="p-2 text-sm text-muted-foreground">
              {strings.github.noPulls}
            </p>
          ) : null}
          {pulls.data?.map((pull) => (
            <button
              key={pull.number}
              type="button"
              onClick={() => setSelected(pull.number)}
              aria-current={pull.number === selected ? "true" : undefined}
              className={cn(
                "mb-0.5 w-full rounded-md px-3 py-2 text-left transition-colors hover:bg-accent/60",
                pull.number === selected && "bg-primary/10 text-primary",
              )}
            >
              <span className="block truncate text-[12.5px]">
                #{pull.number} {pull.title}
              </span>
              <span className="mt-0.5 block truncate font-mono text-[10.5px] text-muted-foreground">
                {pull.author} · {pull.head} → {pull.base}
                {pull.draft ? " · borrador" : ""}
              </span>
            </button>
          ))}
        </div>
      </aside>

      <div className="overflow-auto p-6">
        {detail.isLoading ? <LoadingState /> : null}
        {detail.isError ? (
          <ErrorState
            error={detail.error}
            onRetry={() => void detail.refetch()}
            className="mb-3"
          />
        ) : null}
        {detail.data ? (
          <div className="space-y-4">
            <header className="border-b border-border/70 pb-3">
              <div className="flex items-start justify-between gap-3">
                <h2 className="font-heading text-[21px] leading-tight">
                  #{detail.data.number} {detail.data.title}
                </h2>
                <Button
                  size="xs"
                  variant="outline"
                  onClick={() => void openUrl(detail.data!.url)}
                >
                  {strings.github.open}
                </Button>
              </div>
              <p className="mt-1 font-mono text-[10.5px] text-muted-foreground">
                {detail.data.author} · {detail.data.head} →{" "}
                {detail.data.base} ·{" "}
                {formatDateTime(detail.data.updatedAt)}
                {detail.data.draft ? ` · ${strings.github.draft}` : ""}
              </p>
            </header>

            {detail.data.body ? (
              <p className="whitespace-pre-wrap text-sm">{detail.data.body}</p>
            ) : null}

            <section>
              <h3 className="mb-2 text-sm font-medium">
                {strings.github.checks}
              </h3>
              {detail.data.checks.length === 0 ? (
                <p className="text-sm text-muted-foreground">
                  {strings.github.noChecks}
                </p>
              ) : (
                <ul className="mt-3 divide-y divide-border/70 rounded-xl border border-border bg-card px-4 empty:hidden">
                  {detail.data.checks.map((check) => (
                    <li
                      key={check.name}
                      className="flex items-center gap-2 py-2 text-[12.5px]"
                    >
                      <span
                        className={cn(
                          "size-2 rounded-full bg-current",
                          checkTone(check),
                        )}
                      />
                      <span className="min-w-0 flex-1 truncate">
                        {check.name}
                      </span>
                      <span
                        className={cn(
                          "text-xs",
                          checkTone(check),
                        )}
                      >
                        {check.conclusion ?? check.status}
                      </span>
                      {check.detailsUrl || check.htmlUrl ? (
                        <Button
                          size="xs"
                          variant="ghost"
                          onClick={() =>
                            void openUrl(
                              (check.detailsUrl ?? check.htmlUrl) as string,
                            )
                          }
                        >
                          {strings.github.open}
                        </Button>
                      ) : null}
                    </li>
                  ))}
                </ul>
              )}
            </section>
          </div>
        ) : pulls.data && pulls.data.length > 0 ? (
          <p className="text-sm text-muted-foreground">
            {strings.github.selectPull}
          </p>
        ) : null}      </div>

      <CreatePullDialog
        projectId={project.id}
        baseDefault={project.defaultBranch ?? "main"}
        open={createOpen}
        onOpenChange={setCreateOpen}
        onCreated={(pull) => {
          setState("open");
          setSelected(pull.number);
        }}
      />
    </div>
  );
}
