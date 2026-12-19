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
    <div className="h-full overflow-auto">
      <div className="w-full animate-enter px-6 py-6 xl:px-8">
        <form
          className="flex flex-wrap items-end gap-3 rounded-xl border border-border bg-card p-4"
          onSubmit={submit}
        >
          <div className="min-w-56 flex-1 space-y-1.5">
            <label
              htmlFor="new-branch"
              className="text-[11px] text-muted-foreground"
            >
              {strings.branches.create}
            </label>
            <Input
              id="new-branch"
              className="h-9"
              value={name}
              placeholder={strings.branches.namePlaceholder}
              onChange={(event) => setName(event.target.value)}
            />
          </div>
          <label className="flex h-9 items-center gap-2 text-[11.5px] text-muted-foreground">
            <input
              type="checkbox"
              className="size-3.5 accent-primary"
              checked={checkoutNew}
              onChange={(event) => setCheckoutNew(event.target.checked)}
            />
            {strings.branches.checkoutOnCreate}
          </label>
          <Button type="submit" className="h-9" disabled={create.isPending}>
            {create.isPending
              ? strings.common.working
              : strings.branches.create}
          </Button>
          {error ? (
            <p role="alert" className="w-full text-[12.5px] text-destructive">
              {error}
            </p>
          ) : null}
        </form>

        {branches.isLoading ? <LoadingState className="py-6" /> : null}
        {branches.isError ? (
          <ErrorState
            error={branches.error}
            onRetry={() => void branches.refetch()}
            className="my-4"
          />
        ) : null}

        {branches.data && branches.data.length === 0 ? (
          <p className="py-8 text-[13px] text-muted-foreground">
            {strings.branches.noBranches}
          </p>
        ) : null}

        <ul className="mt-4 divide-y divide-border/60 overflow-hidden rounded-xl border border-border bg-card empty:hidden">
          {branches.data?.map((branch) => (
            <li
              key={branch.name}
              className="flex flex-wrap items-center gap-2.5 px-4 py-3 transition-colors hover:bg-accent/40"
            >
              <span
                className={cn(
                  "size-1.5 shrink-0 rounded-full",
                  branch.isCurrent ? "bg-ring" : "bg-border",
                )}
              />
              <GitBranchIcon className="size-3.5 shrink-0 text-muted-foreground" />
              <span
                className={cn(
                  "font-mono text-[13px]",
                  branch.isCurrent && "text-foreground",
                )}
              >
                {branch.name}
              </span>
              {branch.isCurrent ? (
                <span className="text-[10.5px] text-ring">
                  {strings.branches.current}
                </span>
              ) : null}
              {branch.upstream ? (
                <span className="truncate font-mono text-[10.5px] text-muted-foreground">
                  → {branch.upstream}
                </span>
              ) : null}

              <span className="ml-auto flex gap-1.5">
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
                      className="text-muted-foreground hover:text-destructive"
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
    </div>
  );
}
