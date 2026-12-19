import { useEffect, useState } from "react";
import { MinusIcon, PlusIcon } from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import type { FileChange, Project } from "@/lib/bindings";
import { api, toAppError } from "@/lib/api";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { DiffView } from "./DiffView";
import { ConflictEditor } from "./ConflictEditor";
import { ErrorState, LoadingState } from "@/components/state";
import { useConflicts, useDiff, useGitAction, useStatus } from "./hooks";

type Selection = { path: string; staged: boolean };

function FileRow({
  change,
  staged,
  active,
  onSelect,
  onAction,
  actionLabel,
}: {
  change: FileChange;
  staged: boolean;
  active: boolean;
  onSelect: () => void;
  onAction: () => void;
  actionLabel: string;
}) {
  return (
    <div
      className={cn(
        "flex items-center gap-1 rounded-md px-2 py-1 transition-colors hover:bg-accent/60",
        active && "bg-primary/10 text-primary",
      )}
    >
      <button
        type="button"
        onClick={onSelect}
        className="min-w-0 flex-1 truncate py-1 text-left font-mono text-[11.5px]"
        title={change.path}
      >
        {change.path}
      </button>
      <Button
        size="icon-xs"
        variant="ghost"
        aria-label={`${actionLabel} ${change.path}`}
        title={actionLabel}
        onClick={onAction}
      >
        {staged ? <MinusIcon /> : <PlusIcon />}
      </Button>
    </div>
  );
}

export function ChangesTab({ project }: { project: Project }) {
  const statusQuery = useStatus(project.id);
  const status = statusQuery.data;
  const { data: conflicts = [] } = useConflicts(project.id);

  const [selection, setSelection] = useState<Selection | null>(null);
  const [selectedHunks, setSelectedHunks] = useState<Set<number>>(new Set());
  const [message, setMessage] = useState("");
  const [amend, setAmend] = useState(false);
  const [editingConflict, setEditingConflict] = useState<string | null>(null);

  const diffQuery = useDiff(
    project.id,
    selection?.staged ?? false,
    selection?.path ?? null,
  );
  const file =
    diffQuery.data?.find((candidate) => candidate.path === selection?.path) ??
    diffQuery.data?.[0] ??
    null;

  useEffect(() => {
    if (!status || !selection) return;
    const exists = selection.staged
      ? status.staged.some((change) => change.path === selection.path)
      : status.unstaged.some((change) => change.path === selection.path) ||
        status.untracked.includes(selection.path);
    if (!exists) {
      setSelection(null);
      setSelectedHunks(new Set());
    }
  }, [status, selection]);

  const stage = useGitAction(
    project.id,
    (paths: string[]) => api.gitStage(project.id, paths),
    () => setSelectedHunks(new Set()),
  );
  const unstage = useGitAction(project.id, (paths: string[]) =>
    api.gitUnstage(project.id, paths),
  );
  const stageHunks = useGitAction(
    project.id,
    (args: { path: string; ids: number[] }) =>
      api.gitStageHunks(project.id, args.path, args.ids),
    () => setSelectedHunks(new Set()),
  );
  const commit = useGitAction(
    project.id,
    (args: { message: string; amend: boolean }) =>
      api.gitCommit(project.id, args.message, args.amend),
    () => {
      setMessage("");
      setAmend(false);
      toast.success(strings.toast.committed);
    },
  );
  const fetchAction = useGitAction<void, null>(
    project.id,
    () => api.gitFetch(project.id),
    () => toast.success(strings.toast.fetched),
  );
  const pull = useGitAction<void, Awaited<ReturnType<typeof api.gitPull>>>(
    project.id,
    () => api.gitPull(project.id),
    (result) => {
      if (result.outcome === "conflicted") {
        toast.warning(
          `Conflictos en: ${result.conflicts.join(", ") || "varios archivos"}`,
        );
      } else {
        toast.success(result.message);
      }
    },
  );
  const push = useGitAction<void, string>(
    project.id,
    () => api.gitPush(project.id),
    (branch) => toast.success(`${strings.toast.pushed} (${branch})`),
  );
  const resolve = useGitAction(
    project.id,
    (args: { path: string; strategy: "ours" | "theirs" }) =>
      api.gitResolveConflict(project.id, args.path, args.strategy),
    () => toast.success("Conflicto resuelto."),
  );

  function select(path: string, staged: boolean) {
    setSelection({ path, staged });
    setSelectedHunks(new Set());
  }

  function toggleHunk(id: number) {
    setSelectedHunks((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }

  const canCommit =
    message.trim().length > 0 &&
    !commit.isPending &&
    (amend || (status?.staged.length ?? 0) > 0);

  return (
    <section className="flex h-full flex-col overflow-hidden">
      <div className="flex flex-wrap items-center gap-3 border-b border-border/80 px-6 py-2.5 text-sm">
        <span className="font-mono text-[12.5px] font-medium">
          {status?.branch ?? (status?.detached ? "detached" : "—")}
        </span>
        {status?.upstream ? (
          <span className="text-[11px] text-muted-foreground">
            {status.upstream}
          </span>
        ) : null}
        {status && (status.ahead > 0 || status.behind > 0) ? (
          <span className="font-mono text-[10.5px] tabular-nums text-muted-foreground">
            {status.ahead} {strings.changes.ahead} · {status.behind}{" "}
            {strings.changes.behind}
          </span>
        ) : null}

        <div className="ml-auto flex items-center gap-1.5">
          <Button
            size="xs"
            variant="outline"
            onClick={() => fetchAction.mutate(undefined)}
            disabled={fetchAction.isPending}
          >
            {strings.changes.fetch}
          </Button>
          <Button
            size="xs"
            variant="outline"
            onClick={() => pull.mutate(undefined)}
            disabled={pull.isPending}
          >
            {strings.changes.pull}
          </Button>
          <Button
            size="xs"
            onClick={() => push.mutate(undefined)}
            disabled={push.isPending}
          >
            {strings.changes.push}
          </Button>
        </div>
      </div>

      {statusQuery.isError ? (
        <p className="border-b px-4 py-2 text-sm text-destructive">
          {toAppError(statusQuery.error).message}
        </p>
      ) : null}

      {conflicts.length > 0 ? (
        <div className="border-b border-destructive/25 bg-destructive/8 px-6 py-2.5">
          <p className="text-[12.5px] font-medium">{strings.changes.conflicts}</p>
          <ul className="mt-1 space-y-1">
            {conflicts.map((conflict) => (
              <li
                key={conflict.path}
                className="flex flex-wrap items-center justify-between gap-2"
              >
                <span className="font-mono text-xs">{conflict.path}</span>
                <span className="flex gap-1">
                  <Button
                    size="xs"
                    variant="outline"
                    disabled={!conflict.hasOurs || resolve.isPending}
                    onClick={() =>
                      resolve.mutate({
                        path: conflict.path,
                        strategy: "ours",
                      })
                    }
                  >
                    {strings.changes.resolveOurs}
                  </Button>
                  <Button
                    size="xs"
                    variant="outline"
                    disabled={!conflict.hasTheirs || resolve.isPending}
                    onClick={() =>
                      resolve.mutate({
                        path: conflict.path,
                        strategy: "theirs",
                      })
                    }
                  >
                    {strings.changes.resolveTheirs}
                  </Button>
                  <Button
                    size="xs"
                    variant="ghost"
                    onClick={() => setEditingConflict(conflict.path)}
                  >
                    {strings.changes.editManual}
                  </Button>
                </span>
              </li>
            ))}
          </ul>
        </div>
      ) : null}

      <div className="grid flex-1 grid-cols-[270px_1fr] overflow-hidden">
        <aside className="space-y-5 overflow-auto border-r border-border/70 bg-card/50 p-3">
          {statusQuery.isLoading ? (
            <LoadingState className="p-2" />
          ) : null}

          {status?.clean ? (
            <p className="text-xs text-muted-foreground">
              {strings.changes.cleanHint}
            </p>
          ) : (
            <>
              {status && status.staged.length > 0 ? (
                <div>
                  <div className="mb-1 flex items-center justify-between">
                    <h3 className="text-[11px] font-medium text-muted-foreground">
                      {strings.changes.staged} ({status.staged.length})
                    </h3>
                    <button
                      type="button"
                      className="text-[11px] text-muted-foreground underline-offset-2 hover:text-foreground hover:underline"
                      onClick={() =>
                        unstage.mutate(status.staged.map((change) => change.path))
                      }
                    >
                      {strings.changes.unstage}
                    </button>
                  </div>
                  {status.staged.map((change) => (
                    <FileRow
                      key={change.path}
                      change={change}
                      staged
                      active={
                        selection?.staged === true && selection.path === change.path
                      }
                      onSelect={() => select(change.path, true)}
                      onAction={() => unstage.mutate([change.path])}
                      actionLabel={strings.changes.unstage}
                    />
                  ))}
                </div>
              ) : null}

              {status && status.unstaged.length > 0 ? (
                <div>
                  <div className="mb-1 flex items-center justify-between">
                    <h3 className="text-[11px] font-medium text-muted-foreground">
                      {strings.changes.unstaged} ({status.unstaged.length})
                    </h3>
                    <button
                      type="button"
                      className="text-[11px] text-muted-foreground underline-offset-2 hover:text-foreground hover:underline"
                      onClick={() =>
                        stage.mutate(status.unstaged.map((change) => change.path))
                      }
                    >
                      {strings.changes.stageAll}
                    </button>
                  </div>
                  {status.unstaged.map((change) => (
                    <FileRow
                      key={change.path}
                      change={change}
                      staged={false}
                      active={
                        selection?.staged === false && selection.path === change.path
                      }
                      onSelect={() => select(change.path, false)}
                      onAction={() => stage.mutate([change.path])}
                      actionLabel={strings.changes.stage}
                    />
                  ))}
                </div>
              ) : null}

              {status && status.untracked.length > 0 ? (
                <div>
                  <div className="mb-1 flex items-center justify-between">
                    <h3 className="text-[11px] font-medium text-muted-foreground">
                      {strings.changes.untracked} ({status.untracked.length})
                    </h3>
                    <button
                      type="button"
                      className="text-[11px] text-muted-foreground underline-offset-2 hover:text-foreground hover:underline"
                      onClick={() => stage.mutate(status.untracked)}
                    >
                      {strings.changes.stageAll}
                    </button>
                  </div>
                  {status.untracked.map((path) => (
                    <FileRow
                      key={path}
                      change={{
                        path,
                        oldPath: null,
                        kind: "untracked",
                        additions: 0,
                        deletions: 0,
                      }}
                      staged={false}
                      active={
                        selection?.staged === false && selection.path === path
                      }
                      onSelect={() => select(path, false)}
                      onAction={() => stage.mutate([path])}
                      actionLabel={strings.changes.stage}
                    />
                  ))}
                </div>
              ) : null}
            </>
          )}
        </aside>

        <div className="overflow-auto p-5">
          {selection && diffQuery.isLoading ? <LoadingState /> : null}
          {selection && diffQuery.isError ? (
            <ErrorState
              error={diffQuery.error}
              onRetry={() => void diffQuery.refetch()}
              className="mb-3"
            />
          ) : null}
          {!selection ? (
            <p className="text-sm text-muted-foreground">
              {strings.changes.selectFile}
            </p>
          ) : null}
          {selection &&
          !diffQuery.isLoading &&
          !diffQuery.isError &&
          file ? (
            <DiffView
              file={file}
              selectable={!selection.staged}
              selectedHunks={selectedHunks}
              onToggleHunk={toggleHunk}
              onStageHunks={() =>
                stageHunks.mutate({
                  path: selection.path,
                  ids: Array.from(selectedHunks),
                })
              }
              staging={stageHunks.isPending}
            />
          ) : null}

          <div className="mt-5 border-t border-border/70 pt-4">
            <textarea
              className="min-h-20 w-full resize-y rounded-md border border-input bg-background/40 p-2.5 text-[13px] leading-relaxed outline-none transition-colors placeholder:text-muted-foreground/70 focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/25"
              placeholder={strings.changes.commitMessagePlaceholder}
              aria-label={strings.changes.commitMessage}
              value={message}
              onChange={(event) => setMessage(event.target.value)}
            />
            <div className="mt-2.5 flex items-center justify-between gap-3">
              <label className="flex items-center gap-2 text-[11.5px] text-muted-foreground">
                <input
                  type="checkbox"
                  className="size-3.5 accent-primary"
                  checked={amend}
                  onChange={(event) => setAmend(event.target.checked)}
                />
                {strings.changes.amend}
              </label>
              <Button
                size="sm"
                disabled={!canCommit}
                onClick={() => commit.mutate({ message, amend })}
              >
                {commit.isPending
                  ? strings.common.working
                  : strings.changes.commit}
              </Button>
            </div>
          </div>
        </div>
      </div>

      <ConflictEditor
        projectId={project.id}
        path={editingConflict}
        open={editingConflict !== null}
        onOpenChange={(open) => {
          if (!open) setEditingConflict(null);
        }}
        onResolved={() => setEditingConflict(null)}
      />
    </section>
  );
}
