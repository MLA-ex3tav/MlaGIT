import { useState, type ComponentType } from "react";
import { openPath, openUrl } from "@tauri-apps/plugin-opener";
import {
  CloudUploadIcon,
  ExternalLinkIcon,
  FolderOpenIcon,
  GitBranchIcon,
  HomeIcon,
  Trash2Icon,
} from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import {
  FrameworkIcon,
  GithubLogo,
} from "@/components/brand-icon";
import { usePublishInfo } from "@/features/publish/hooks";
import { ProjectOverview } from "@/features/projects/ProjectOverview";
import { useRemoveProject } from "@/features/projects/hooks";
import type { Project } from "@/lib/bindings";
import { toAppError } from "@/lib/api";
import { repoSegment } from "@/lib/format";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { CodeTab } from "./CodeTab";
import { DeploysTab } from "@/features/deploys/DeploysTab";
import { GithubTab } from "@/features/github/GithubTab";

type TabId = "overview" | "code" | "github" | "deploys";

const tabs: Array<{
  id: TabId;
  label: string;
  icon: ComponentType<{ className?: string }>;
}> = [
  { id: "overview", label: strings.tabs.overview, icon: HomeIcon },
  { id: "code", label: strings.tabs.code, icon: GitBranchIcon },
  { id: "github", label: strings.tabs.github, icon: GithubLogo },
  { id: "deploys", label: strings.tabs.deploys, icon: CloudUploadIcon },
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
  const info = usePublishInfo(project.id);
  const repoFullName = repoSegment(project.githubOwner, project.githubRepo);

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
      <header className="shrink-0 border-b px-4 py-3">
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="truncate font-heading text-lg font-semibold">
                {project.name}
              </h2>
              {info.data?.framework ? (
                <span className="flex items-center gap-1 rounded-full border bg-muted/40 px-2 py-0.5 text-[10px] uppercase tracking-wide text-muted-foreground">
                  <FrameworkIcon
                    framework={info.data.kind}
                    className="size-3"
                  />
                  {info.data.framework}
                </span>
              ) : null}
            </div>
            <p className="truncate text-xs text-muted-foreground">
              {repoFullName ?? project.path}
            </p>
          </div>

          <div className="flex shrink-0 items-center gap-1">
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="Abrir carpeta"
              title="Abrir carpeta"
              onClick={() => void openPath(project.path).catch(() => undefined)}
            >
              <FolderOpenIcon />
            </Button>
            {repoFullName ? (
              <Button
                variant="ghost"
                size="icon-sm"
                aria-label="Abrir repositorio"
                title="Abrir repositorio"
                onClick={() =>
                  void openUrl(`https://github.com/${repoFullName}`).catch(
                    () => undefined,
                  )
                }
              >
                <ExternalLinkIcon />
              </Button>
            ) : null}
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="Quitar proyecto"
              title="Quitar proyecto"
              onClick={() => void handleRemove()}
              disabled={remove.isPending}
            >
              <Trash2Icon />
            </Button>
          </div>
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
                "flex items-center gap-1.5 rounded-md px-3 py-1.5 text-sm text-muted-foreground transition-colors hover:bg-accent",
                tab === item.id && "bg-accent text-foreground",
              )}
            >
              <item.icon className="size-4" />
              {item.label}
            </button>
          ))}
        </div>
      </header>

      <div className="min-h-0 flex-1 overflow-hidden">
        {tab === "overview" ? <ProjectOverview project={project} /> : null}
        {tab === "code" ? <CodeTab project={project} /> : null}
        {tab === "github" ? <GithubTab project={project} /> : null}
        {tab === "deploys" ? <DeploysTab project={project} /> : null}
      </div>
    </section>
  );
}
