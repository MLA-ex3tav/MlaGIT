import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { HistoryIcon, SaveIcon } from "lucide-react";
import { toast } from "sonner";

import { ErrorState, LoadingState } from "@/components/state";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { gitKeys } from "@/features/git/hooks";
import { api, toAppError } from "@/lib/api";
import type { WebCheckpoint } from "@/lib/bindings";
import { formatDateTime } from "@/lib/format";
import { strings } from "@/lib/strings";

const labels = strings.webCheckpoints;

export function WebCheckpoints({
  projectId,
  renderActions,
  onRestored,
}: {
  projectId: string;
  renderActions?: (actions: {
    save: () => void;
    history: () => void;
    busy: boolean;
    saving: boolean;
  }) => React.ReactNode;
  onRestored?: () => void;
}) {
  const client = useQueryClient();
  const [open, setOpen] = useState(false);
  const [target, setTarget] = useState<WebCheckpoint | null>(null);
  const queryKey = ["web-checkpoints", projectId] as const;
  const versions = useQuery({
    queryKey,
    queryFn: () => api.webCheckpoints(projectId),
    enabled: open,
  });
  const save = useMutation({
    mutationFn: () => api.saveWebCheckpoint(projectId),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey });
      toast.success(labels.saved);
    },
    onError: (error) => toast.error(toAppError(error).message),
  });
  const restore = useMutation({
    mutationFn: (id: string) => api.restoreWebCheckpoint(projectId, id),
    onSuccess: () => {
      setTarget(null);
      setOpen(false);
      toast.success(labels.restored);
      onRestored?.();
    },
    onSettled: () => {
      void client.invalidateQueries({ queryKey });
      void client.invalidateQueries({ queryKey: gitKeys.all(projectId) });
      void client.invalidateQueries({ queryKey: ["publish", projectId] });
    },
  });
  const busy = save.isPending || restore.isPending;

  function goBack() {
    restore.reset();
    setTarget(null);
  }

  return (
    <>
      {renderActions ? (
        renderActions({
          save: () => save.mutate(),
          history: () => setOpen(true),
          busy,
          saving: save.isPending,
        })
      ) : (
        <>
          <Button variant="outline" size="lg" onClick={() => save.mutate()} disabled={busy}>
            <SaveIcon aria-hidden="true" />
            {save.isPending ? labels.saving : labels.save}
          </Button>
          <Button variant="ghost" size="lg" onClick={() => setOpen(true)}>
            <HistoryIcon aria-hidden="true" />
            {labels.history}
          </Button>
        </>
      )}

      <Dialog
        open={open}
        onOpenChange={(next) => {
          if (restore.isPending) return;
          setOpen(next);
          if (!next) goBack();
        }}
      >
        <DialogContent className="sm:max-w-lg" showCloseButton={!restore.isPending}>
          <DialogHeader>
            <DialogTitle>{target ? labels.restoreTitle : labels.history}</DialogTitle>
            <DialogDescription>{target ? labels.restoreHint : labels.description}</DialogDescription>
          </DialogHeader>
          {target ? (
            <div className="space-y-2">
              <time dateTime={target.createdAt} className="font-medium">
                {formatDateTime(target.createdAt, true)}
              </time>
              {restore.isError ? <ErrorState error={restore.error} /> : null}
            </div>
          ) : versions.isLoading ? (
            <LoadingState />
          ) : versions.isError ? (
            <ErrorState error={versions.error} onRetry={() => void versions.refetch()} />
          ) : versions.data?.length ? (
            <ul className="max-h-72 divide-y divide-border overflow-auto rounded-lg border border-border">
              {versions.data.map((version) => (
                <li key={version.id} className="flex items-center justify-between gap-3 px-3 py-2.5">
                  <span className="min-w-0 text-xs">
                    <time dateTime={version.createdAt}>{formatDateTime(version.createdAt, true)}</time>
                    {version.automatic ? (
                      <span className="block text-muted-foreground">{labels.automatic}</span>
                    ) : null}
                  </span>
                  <Button size="sm" variant="outline" disabled={busy} onClick={() => setTarget(version)}>
                    {labels.restore}
                  </Button>
                </li>
              ))}
            </ul>
          ) : (
            <p className="text-sm text-muted-foreground">{labels.empty}</p>
          )}
          {target ? (
            <DialogFooter>
              <Button variant="outline" disabled={busy} onClick={goBack}>{labels.back}</Button>
              <Button disabled={busy} onClick={() => restore.mutate(target.id)}>
                {restore.isPending ? labels.restoring : labels.restore}
              </Button>
            </DialogFooter>
          ) : null}
        </DialogContent>
      </Dialog>
    </>
  );
}
