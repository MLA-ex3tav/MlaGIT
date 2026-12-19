import { Suspense, lazy, useCallback, useState, type ComponentType } from "react";
import { Tabs } from "@base-ui/react/tabs";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  CloudUploadIcon,
  ExternalLinkIcon,
  FolderOpenIcon,
  GitBranchIcon,
  Loader2Icon,
  PackageIcon,
  TerminalIcon,
  Trash2Icon,
  XCircleIcon,
} from "lucide-react";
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
import {
  FrameworkIcon,
  GithubLogo,
} from "@/components/brand-icon";
import { LoadingState } from "@/components/state";
import { usePublishInfo } from "@/features/publish/hooks";
import { usePreviewStore } from "@/features/publish/preview-store";
import { useProjectTasksStore } from "@/features/publish/project-tasks-store";
import { ProjectOverview } from "@/features/projects/ProjectOverview";
import { useRemoveProject } from "@/features/projects/hooks";
import type { Project } from "@/lib/bindings";
import { api, toAppError } from "@/lib/api";
import { notifyOpenError } from "@/lib/notify";
import { compactPath, repoSegment } from "@/lib/format";
import { strings } from "@/lib/strings";

// Las pestañas y el visor se cargan bajo demanda: el arranque solo necesita
// "Publicación". Al volver a una pestaña ya visitada se conserva su estado.
const CodeTab = lazy(() =>
  import("./CodeTab").then((module) => ({ default: module.CodeTab })),
);
const GithubTab = lazy(() =>
  import("@/features/github/GithubTab").then((module) => ({
    default: module.GithubTab,
  })),
);
const DeploysTab = lazy(() =>
  import("@/features/deploys/DeploysTab").then((module) => ({
    default: module.DeploysTab,
  })),
);
const WebPreviewPane = lazy(() =>
  import("@/features/publish/WebPreviewPane").then((module) => ({
    default: module.WebPreviewPane,
  })),
);

type TabId = "overview" | "code" | "github" | "deploys";

const tabs: Array<{
  id: TabId;
  label: string;
  icon: ComponentType<{ className?: string }>;
}> = [
  { id: "overview", label: strings.tabs.overview, icon: PackageIcon },
  { id: "code", label: strings.tabs.code, icon: GitBranchIcon },
  { id: "github", label: strings.tabs.github, icon: GithubLogo },
  { id: "deploys", label: strings.tabs.deploys, icon: CloudUploadIcon },
];

export function ProjectWorkspace({
  project,
  searchingFolder = false,
  onRemoved,
}: {
  project: Project;
  searchingFolder?: boolean;
  onRemoved: () => void;
}) {
  const [removeOpen, setRemoveOpen] = useState(false);
  const [activeTab, setActiveTab] = useState<TabId>("overview");
  const [visitedTabs, setVisitedTabs] = useState<ReadonlySet<TabId>>(
    () => new Set<TabId>(["overview"]),
  );
  const handleTabChange = useCallback((value: unknown) => {
    if (typeof value !== "string") return;
    const next = value as TabId;
    setActiveTab(next);
    setVisitedTabs((current) =>
      current.has(next) ? current : new Set(current).add(next),
    );
  }, []);
  const remove = useRemoveProject();
  const info = usePublishInfo(project.id);
  const previewUrl = usePreviewStore((state) =>
    state.projectId === project.id ? state.url : null,
  );
  const desktopPreview = usePreviewStore(
    (state) => state.projectId === project.id && state.mode === "desktop",
  );
  const repoFullName = repoSegment(project.githubOwner, project.githubRepo);
  const consoleState = useProjectTasksStore((state) => state.console);
  const openConsole = useProjectTasksStore((state) => state.openConsole);
  const closeConsole = useProjectTasksStore((state) => state.closeConsole);
  const taskEntry = useProjectTasksStore(
    (state) => state.tasks[project.id],
  );
  const consoleOpenHere =
    consoleState.open && consoleState.projectId === project.id;
  const buildActive =
    taskEntry?.active?.kind === "build" ||
    taskEntry?.active?.kind === "buildAndPublish";
  const hasBuildView = Boolean(taskEntry?.buildResult) || buildActive;

  async function handleRemove() {
    try {
      await remove.mutateAsync(project.id);
      setRemoveOpen(false);
      toast.success(strings.toast.projectRemoved);
      onRemoved();
    } catch (cause) {
      toast.error(toAppError(cause).message);
    }
  }

  const workspace = (
    <Tabs.Root
      value={activeTab}
      onValueChange={handleTabChange}
      inert={desktopPreview}
      className="flex h-full min-w-0 flex-1 flex-col overflow-hidden"
    >
      <header className="shrink-0 border-b border-border/80 bg-background pb-2.5">
        <div className="flex items-center justify-between gap-4 px-6 pb-3 pt-3.5 xl:px-8">
          <div className="min-w-0">
            <h2 className="truncate font-heading text-[24px] leading-tight" title={project.name}>
              {project.name}
            </h2>
            <div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
              <span className="truncate font-mono text-[11px]" title={project.path}>
                {repoFullName ?? compactPath(project.path)}
              </span>
              {project.pathExists === false ? (
                <span
                  role="status"
                  className="flex items-center gap-1 border-l border-destructive/40 pl-2.5 text-destructive"
                >
                  {searchingFolder ? (
                    <Loader2Icon
                      aria-hidden="true"
                      className="size-3.5 animate-spin"
                    />
                  ) : (
                    <XCircleIcon aria-hidden="true" className="size-3.5" />
                  )}
                  {searchingFolder
                    ? strings.sidebar.folderSearching
                    : strings.overview.folderMissing}
                </span>
              ) : null}
              {info.data?.framework ? (
                <span className="flex items-center gap-1.5 border-l border-border/70 pl-2.5">
                  <FrameworkIcon
                    framework={info.data.kind}
                    className="size-3"
                  />
                  {info.data.framework}
                </span>
              ) : null}
            </div>
          </div>

          <div className="flex shrink-0 items-center gap-1">
            <Button
              variant={consoleOpenHere ? "secondary" : "outline"}
              size="default"
              aria-label={
                consoleOpenHere
                  ? strings.publish.consoleClose
                  : strings.publish.consoleOpenAction
              }
              aria-pressed={consoleOpenHere}
              title={strings.publish.consoleTitle}
              onClick={() => {
                if (consoleOpenHere) closeConsole();
                else
                  openConsole(
                    project.id,
                    project.name,
                    hasBuildView ? "output" : "terminal",
                  );
              }}
            >
              <TerminalIcon aria-hidden="true" />
              <span className="hidden lg:inline">
                {strings.publish.consoleButton}
              </span>
            </Button>
            <Button
              variant="outline"
              size="default"
              aria-label="Abrir carpeta"
              title="Abrir carpeta"
              onClick={() =>
                void api.openProjectPath(project.id, project.path).catch(notifyOpenError)
              }
            >
              <FolderOpenIcon aria-hidden="true" />
              <span className="hidden lg:inline">Abrir carpeta</span>
            </Button>
            {repoFullName ? (
              <Button
                variant="ghost"
                size="icon-sm"
                className="text-muted-foreground hover:text-foreground"
                aria-label="Abrir repositorio"
                title="Abrir repositorio"
                onClick={() =>
                  void openUrl(`https://github.com/${repoFullName}`).catch(
                    notifyOpenError,
                  )
                }
              >
                <ExternalLinkIcon />
              </Button>
            ) : null}
            <Button
              variant="ghost"
              size="icon-sm"
              className="text-muted-foreground hover:text-destructive"
              aria-label="Quitar proyecto"
              title="Quitar proyecto"
              onClick={() => setRemoveOpen(true)}
              disabled={remove.isPending}
            >
              <Trash2Icon />
            </Button>
          </div>
        </div>

        <Tabs.List
          aria-label="Secciones del proyecto"
          className="workspace-tabs mx-6 max-w-[calc(100%-3rem)] xl:mx-8"
        >
          {tabs.map((item) => (
            <Tabs.Tab
              key={item.id}
              value={item.id}
              className="flex items-center gap-2 text-[13px] whitespace-nowrap"
            >
              <item.icon className="size-4" />
              {item.label}
            </Tabs.Tab>
          ))}
          <Tabs.Indicator className="workspace-indicator" />
        </Tabs.List>
      </header>

      <Tabs.Panel value="overview" keepMounted className="workspace-panel">
        <ProjectOverview project={project} />
      </Tabs.Panel>
      {visitedTabs.has("code") ? (
        <Tabs.Panel value="code" keepMounted className="workspace-panel">
          <Suspense fallback={<LoadingState />}>
            <CodeTab project={project} />
          </Suspense>
        </Tabs.Panel>
      ) : null}
      {visitedTabs.has("github") ? (
        <Tabs.Panel value="github" keepMounted className="workspace-panel">
          <Suspense fallback={<LoadingState />}>
            <GithubTab project={project} />
          </Suspense>
        </Tabs.Panel>
      ) : null}
      {visitedTabs.has("deploys") ? (
        <Tabs.Panel value="deploys" keepMounted className="workspace-panel">
          <Suspense fallback={<LoadingState />}>
            <DeploysTab project={project} />
          </Suspense>
        </Tabs.Panel>
      ) : null}

      <Dialog open={removeOpen} onOpenChange={(open) => !remove.isPending && setRemoveOpen(open)}>
        <DialogContent className="sm:max-w-sm">
          <DialogHeader>
            <DialogTitle>{strings.overview.remove}</DialogTitle>
            <DialogDescription>
              {strings.overview.removeConfirm.replace("{name}", () => project.name)}
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setRemoveOpen(false)} disabled={remove.isPending}>
              {strings.common.cancel}
            </Button>
            <Button variant="destructive" onClick={() => void handleRemove()} disabled={remove.isPending}>
              {remove.isPending ? strings.common.working : strings.overview.remove}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </Tabs.Root>
  );

  return (
    <div className="flex h-full overflow-hidden">
      {workspace}
      {previewUrl ? (
        <Suspense fallback={null}>
          <WebPreviewPane project={project} url={previewUrl} />
        </Suspense>
      ) : null}
    </div>
  );
}
