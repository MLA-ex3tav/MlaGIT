import { useState } from "react";
import { Trash2Icon } from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { ProjectOverview } from "@/features/projects/ProjectOverview";
import { useRemoveProject } from "@/features/projects/hooks";
import type { Project } from "@/lib/bindings";
import { toAppError } from "@/lib/api";
import { repoSegment } from "@/lib/format";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { BranchesTab } from "./BranchesTab";
import { ChangesTab } from "./ChangesTab";
import { HistoryTab } from "./HistoryTab";
import { GithubTab } from "@/features/github/GithubTab";
import { DeploysTab } from "@/features/deploys/DeploysTab";
import { PublishTab } from "@/features/publish/PublishTab";

type TabId =
  | "overview"
  | "changes"
  | "history"
  | "branches"
  | "github"
  | "deploys"
  | "publish";

const tabs: Array<{ id: TabId; label: string }> = [
  { id: "overview", label: strings.tabs.overview },
  { id: "changes", label: strings.tabs.changes },
  { id: "history", label: strings.tabs.history },
  { id: "branches", label: strings.tabs.branches },
  { id: "github", label: strings.tabs.github },
  { id: "deploys", label: strings.tabs.deploys },
  { id: "publish", label: strings.tabs.publish },
];

export function ProjectWorkspace({
  project,
  onRemoved,
}: {
  project: Project;
  onRemoved: () => void;
}) {
  const [tab, setTab] = useState<TabId>("overview");
  const remove = useRemoveProject();

  async function handleRemove() {
    if (!window.confirm(strings.overview.removeConfirm)) return;
    try {
      await remove.mutateAsync(project.id);
      toast.success(strings.toast.projectRemoved);
      onRemoved();
    } catch (cause) {
      toast.error(toAppError(cause).message);
    }
  }

  return (
    <section className="flex h-full flex-col overflow-hidden">
      <header className="border-b px-4 py-3">
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0">
            <h2 className="truncate font-heading text-lg font-semibold">
              {project.name}
            </h2>
            <p className="truncate text-xs text-muted-foreground">
              {repoSegment(project.githubOwner, project.githubRepo) ??
                project.path}
            </p>
          </div>
          <Button
            variant="destructive"
            size="sm"
            onClick={() => void handleRemove()}
            disabled={remove.isPending}
          >
            <Trash2Icon />
            {strings.overview.remove}
          </Button>
        </div>

        <div
          role="tablist"
          aria-label="Secciones del proyecto"
          className="mt-3 flex gap-1"
        >
          {tabs.map((item) => (
            <button
              key={item.id}
              type="button"
              role="tab"
              aria-selected={tab === item.id}
              onClick={() => setTab(item.id)}
              className={cn(
                "rounded-md px-3 py-1.5 text-sm text-muted-foreground transition-colors hover:bg-accent",
                tab === item.id && "bg-accent text-foreground",
              )}
            >
              {item.label}
            </button>
          ))}
        </div>
      </header>

      <div className="min-h-0 flex-1 overflow-hidden">
        {tab === "overview" ? <ProjectOverview project={project} /> : null}
        {tab === "changes" ? <ChangesTab project={project} /> : null}
        {tab === "history" ? <HistoryTab project={project} /> : null}
        {tab === "branches" ? <BranchesTab project={project} /> : null}
        {tab === "github" ? <GithubTab project={project} /> : null}
        {tab === "deploys" ? <DeploysTab project={project} /> : null}
        {tab === "publish" ? <PublishTab project={project} /> : null}
      </div>
    </section>
  );
}
