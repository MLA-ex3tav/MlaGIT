import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { api, toAppError } from "@/lib/api";
import { strings } from "@/lib/strings";

import { gitKeys } from "./hooks";

type ConflictEditorProps = {
  projectId: string;
  path: string | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onResolved: () => void;
};

export function ConflictEditor({
  projectId,
  path,
  open,
  onOpenChange,
  onResolved,
}: ConflictEditorProps) {
  const [content, setContent] = useState("");
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const queryClient = useQueryClient();

  useEffect(() => {
    if (!open || !path) return;
    setLoading(true);
    setError(null);
    api
      .gitConflictContent(projectId, path)
      .then(setContent)
      .catch((cause) => setError(toAppError(cause).message))
      .finally(() => setLoading(false));
  }, [open, path, projectId]);

  async function save() {
    if (!path) return;
    setSaving(true);
    setError(null);
    try {
      await api.gitResolveConflictManual(projectId, path, content);
      toast.success(strings.conflict.resolved);
      await queryClient.invalidateQueries({
        queryKey: gitKeys.all(projectId),
      });
      onResolved();
      onOpenChange(false);
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setSaving(false);
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{strings.conflict.title}</DialogTitle>
          <DialogDescription className="font-mono text-xs">
            {path}
          </DialogDescription>
        </DialogHeader>

        {loading ? (
          <p className="text-sm text-muted-foreground">
            {strings.conflict.loading}
          </p>
        ) : (
          <textarea
            className="min-h-72 w-full resize-y rounded-md border bg-background p-2 font-mono text-xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
            value={content}
            onChange={(event) => setContent(event.target.value)}
            spellCheck={false}
          />
        )}

        {error ? (
          <p role="alert" className="text-sm text-destructive">
            {error}
          </p>
        ) : null}

        <DialogFooter>
          <Button
            type="button"
            variant="ghost"
            onClick={() => onOpenChange(false)}
          >
            {strings.common.cancel}
          </Button>
          <Button
            type="button"
            onClick={() => void save()}
            disabled={saving || loading}
          >
            {saving ? strings.common.working : strings.conflict.save}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
