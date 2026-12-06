import { useState, type FormEvent } from "react";
import { GitBranchIcon, Trash2Icon } from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ErrorState, LoadingState } from "@/components/state";
import type { Project } from "@/lib/bindings";
import { api } from "@/lib/api";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { useBranches, useGitAction } from "./hooks";

export function BranchesTab({ project }: { project: Project }) {
  const branches = useBranches(project.id);
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [checkoutNew, setCheckoutNew] = useState(true);

  const create = useGitAction(
    project.id,
    (args: { name: string; checkout: boolean }) =>
      api.gitCreateBranch(project.id, args.name, args.checkout),
    () => {
      setName("");
      toast.success(strings.toast.branchCreated);
    },
  );
  const checkout = useGitAction(
    project.id,
    (branch: string) => api.gitCheckout(project.id, branch),
    () => toast.success(strings.toast.checkedOut),
  );
  const merge = useGitAction(
    project.id,
    (branch: string) => api.gitMerge(project.id, branch),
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
  const remove = useGitAction(
    project.id,
    (branch: string) => api.gitDeleteBranch(project.id, branch),
    () => toast.success(strings.toast.branchDeleted),
  );

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!name.trim()) {
      setError(strings.branches.nameRequired);
      return;
    }
    setError(null);
    create.mutate({ name: name.trim(), checkout: checkoutNew });
  }

  return (
    <div className="h-full overflow-auto p-6">
      <form
        className="mb-6 flex flex-wrap items-end gap-2 rounded-lg border p-3"
        onSubmit={submit}
      >
        <div className="min-w-48 flex-1 space-y-1">
          <label
            htmlFor="new-branch"
            className="text-xs text-muted-foreground"
          >
            {strings.branches.create}
          </label>
          <Input
            id="new-branch"
            value={name}
            placeholder={strings.branches.namePlaceholder}
            onChange={(event) => setName(event.target.value)}
          />
        </div>
        <label className="flex items-center gap-2 text-xs text-muted-foreground">
          <input
            type="checkbox"
            className="size-3.5 accent-primary"
            checked={checkoutNew}
            onChange={(event) => setCheckoutNew(event.target.checked)}
          />
          {strings.branches.checkoutOnCreate}
        </label>
        <Button type="submit" disabled={create.isPending}>
          {create.isPending
            ? strings.common.working
            : strings.branches.create}
        </Button>
        {error ? (
          <p role="alert" className="w-full text-sm text-destructive">
            {error}
          </p>
        ) : null}
      </form>

      {branches.isLoading ? <LoadingState /> : null}
      {branches.isError ? (
        <ErrorState
          error={branches.error}
          onRetry={() => void branches.refetch()}
          className="mb-3"
        />
      ) : null}

      {branches.data && branches.data.length === 0 ? (
        <p className="text-sm text-muted-foreground">
          {strings.branches.noBranches}
        </p>
      ) : null}

      <ul className="space-y-1">
        {branches.data?.map((branch) => (
          <li
            key={branch.name}
            className={cn(
              "flex flex-wrap items-center gap-2 rounded-md border px-3 py-2",
              branch.isCurrent && "border-primary/40 bg-accent/50",
            )}
          >
            <GitBranchIcon className="size-4 shrink-0 text-muted-foreground" />
            <span className="font-mono text-sm">{branch.name}</span>
            {branch.isCurrent ? (
              <span className="rounded-full border px-2 py-0.5 text-[10px] uppercase tracking-wide text-muted-foreground">
                {strings.branches.current}
              </span>
            ) : null}
            {branch.upstream ? (
              <span className="text-xs text-muted-foreground">
                → {branch.upstream}
              </span>
            ) : null}

            <span className="ml-auto flex gap-1">
              {!branch.isCurrent ? (
                <>
                  <Button
                    size="xs"
                    variant="outline"
                    disabled={checkout.isPending}
                    onClick={() => checkout.mutate(branch.name)}
                  >
                    {strings.branches.checkout}
                  </Button>
                  <Button
                    size="xs"
                    variant="outline"
                    disabled={merge.isPending}
                    onClick={() => merge.mutate(branch.name)}
                  >
                    {strings.branches.merge}
                  </Button>
                  <Button
                    size="icon-xs"
                    variant="ghost"
                    aria-label={`${strings.branches.delete} ${branch.name}`}
                    title={strings.branches.delete}
                    disabled={remove.isPending}
                    onClick={() => {
                      if (window.confirm(strings.branches.deleteConfirm)) {
                        remove.mutate(branch.name);
                      }
                    }}
                  >
                    <Trash2Icon />
                  </Button>
                </>
              ) : null}
            </span>
          </li>
        ))}
      </ul>
    </div>
  );
}
