import { useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import { ErrorState, LoadingState } from "@/components/state";
import type { Project } from "@/lib/bindings";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { DiffView } from "./DiffView";
import { useCommitDiff, useLog } from "./hooks";

function formatDate(timestamp: number) {
  return new Date(timestamp * 1000).toLocaleString("es-ES", {
    dateStyle: "medium",
    timeStyle: "short",
  });
}

export function HistoryTab({ project }: { project: Project }) {
  const log = useLog(project.id);
  const [sha, setSha] = useState<string | null>(null);

  useEffect(() => {
    if (!log.data || log.data.length === 0) {
      setSha(null);
      return;
    }
    if (!sha || !log.data.some((commit) => commit.sha === sha)) {
      setSha(log.data[0].sha);
    }
  }, [log.data, sha]);

  const detail = useCommitDiff(project.id, sha);
  const [path, setPath] = useState<string | null>(null);

  useEffect(() => {
    setPath(detail.data?.[0]?.path ?? null);
  }, [detail.data]);

  const commit = log.data?.find((candidate) => candidate.sha === sha) ?? null;
  const file = detail.data?.find((candidate) => candidate.path === path) ?? null;

  if (log.isLoading) {
    return <LoadingState className="p-6" />;
  }

  if (log.isError) {
    return (
      <ErrorState
        error={log.error}
        onRetry={() => void log.refetch()}
        className="m-6"
      />
    );
  }

  if (log.data && log.data.length === 0) {
    return (
      <p className="p-6 text-sm text-muted-foreground">
        {strings.history.noCommits}
      </p>
    );
  }

  return (
    <div className="grid h-full grid-cols-[300px_1fr] overflow-hidden">
      <aside className="overflow-auto border-r border-border/70 bg-card/50 p-2">
        {log.data?.map((item) => {
          const active = item.sha === sha;
          return (
            <button
              key={item.sha}
              type="button"
              onClick={() => setSha(item.sha)}
              aria-current={active ? "true" : undefined}
              className={cn(
                "mb-0.5 w-full rounded-md px-3 py-2 text-left transition-colors hover:bg-accent/60",
                active && "bg-primary/10 text-primary",
              )}
            >
              <span className="block truncate text-[12.5px]">{item.summary}</span>
              <span className="mt-0.5 block truncate font-mono text-[10.5px] text-muted-foreground">
                {item.shortSha} · {item.authorName} ·{" "}
                {formatDate(item.timestamp)}
              </span>
            </button>
          );
        })}
      </aside>

      <div className="overflow-auto p-5">
        {detail.isLoading ? <LoadingState /> : null}
        {detail.isError ? (
          <ErrorState
            error={detail.error}
            onRetry={() => void detail.refetch()}
            className="mb-3"
          />
        ) : null}
        {commit ? (
          <>
            <header className="mb-4 border-b border-border/70 pb-3">
              <h2 className="font-heading text-[21px] leading-tight">{commit.summary}</h2>
              <p className="mt-1 font-mono text-[10.5px] text-muted-foreground">
                {commit.shortSha} · {commit.authorName} &lt;{commit.authorEmail}
                &gt; · {formatDate(commit.timestamp)}
              </p>
            </header>

            {detail.data && detail.data.length > 0 ? (
              <>
                <div className="mb-3 flex flex-wrap gap-1">
                  {detail.data.map((change) => (
                    <Button
                      key={change.path}
                      size="xs"
                      variant={change.path === path ? "secondary" : "ghost"}
                      className="font-mono"
                      onClick={() => setPath(change.path)}
                    >
                      {change.path}
                    </Button>
                  ))}
                </div>
                {file ? <DiffView file={file} /> : null}
              </>
            ) : (
              <p className="text-sm text-muted-foreground">
                {strings.changes.noChanges}
              </p>
            )}
          </>
        ) : (
          <p className="text-sm text-muted-foreground">
            {strings.history.selectCommit}
          </p>
        )}
      </div>
    </div>
  );
}
