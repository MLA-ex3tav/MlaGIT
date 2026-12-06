import { useState, type FormEvent } from "react";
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
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api } from "@/lib/api";
import type {
  CreatePullRequest_Deserialize,
  PullRequestSummary,
} from "@/lib/bindings";
import { strings } from "@/lib/strings";

import { useGithubAction } from "./hooks";

type CreatePullDialogProps = {
  projectId: string;
  baseDefault: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCreated: (pull: PullRequestSummary) => void;
};

export function CreatePullDialog({
  projectId,
  baseDefault,
  open,
  onOpenChange,
  onCreated,
}: CreatePullDialogProps) {
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [head, setHead] = useState("");
  const [base, setBase] = useState(baseDefault);
  const [draft, setDraft] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const create = useGithubAction(
    (input: CreatePullRequest_Deserialize) =>
      api.githubCreatePull(projectId, input),
    (pull) => {
      toast.success(strings.github.createdPull);
      setTitle("");
      setBody("");
      setHead("");
      setDraft(false);
      onCreated(pull);
      onOpenChange(false);
    },
  );

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!title.trim()) {
      setError(strings.errors.pullTitleRequired);
      return;
    }
    if (!head.trim()) {
      setError(strings.errors.pullHeadRequired);
      return;
    }
    if (!base.trim()) {
      setError(strings.errors.pullBaseRequired);
      return;
    }
    setError(null);
    create.mutate({
      title: title.trim(),
      body: body.trim() || null,
      head: head.trim(),
      base: base.trim(),
      draft,
    });
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{strings.github.newPull}</DialogTitle>
          <DialogDescription>
            {strings.github.headField} → {strings.github.baseField}
          </DialogDescription>
        </DialogHeader>

        <form className="space-y-3" onSubmit={submit}>
          <div className="space-y-1">
            <Label htmlFor="pr-title">{strings.github.titleField}</Label>
            <Input
              id="pr-title"
              value={title}
              onChange={(event) => setTitle(event.target.value)}
            />
          </div>
          <div className="grid gap-3 sm:grid-cols-2">
            <div className="space-y-1">
              <Label htmlFor="pr-head">{strings.github.headField}</Label>
              <Input
                id="pr-head"
                value={head}
                placeholder="feature/mi-cambio"
                onChange={(event) => setHead(event.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="pr-base">{strings.github.baseField}</Label>
              <Input
                id="pr-base"
                value={base}
                placeholder="main"
                onChange={(event) => setBase(event.target.value)}
              />
            </div>
          </div>
          <div className="space-y-1">
            <Label htmlFor="pr-body">{strings.github.bodyField}</Label>
            <textarea
              id="pr-body"
              className="min-h-24 w-full resize-y rounded-md border bg-background p-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring"
              value={body}
              onChange={(event) => setBody(event.target.value)}
            />
          </div>
          <label className="flex items-center gap-2 text-xs text-muted-foreground">
            <input
              type="checkbox"
              className="size-3.5 accent-primary"
              checked={draft}
              onChange={(event) => setDraft(event.target.checked)}
            />
            {strings.github.draft}
          </label>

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
            <Button type="submit" disabled={create.isPending}>
              {create.isPending
                ? strings.common.working
                : strings.github.create}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
