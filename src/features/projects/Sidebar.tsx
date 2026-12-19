import { Fragment, useEffect, useRef, useState, type ReactElement } from "react";
import {
  AlertCircleIcon,
  ArrowDownToLineIcon,
  CheckIcon,
  Loader2Icon,
  MoonIcon,
  PlusIcon,
  SearchIcon,
  SettingsIcon,
  SunIcon,
  XCircleIcon,
  XIcon,
} from "lucide-react";
import { usePreviewStore } from "@/features/publish/preview-store";
import {
  useProjectTasksStore,
  type ProjectTaskBadge,
} from "@/features/publish/project-tasks-store";
import { useAppUpdaterStore } from "@/features/updater/updater-store";
import { useTheme } from "@/lib/theme";

import { BrandLogo } from "@/components/brand-logo";
import { Button } from "@/components/ui/button";
import { ContextAction, ContextActions } from "@/components/ui/context-menu";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import type { Project } from "@/lib/bindings";
import { compactPath, repoSegment } from "@/lib/format";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { ProjectAvatar } from "./ProjectAvatar";
import { ProjectContextActions, type ChangeProjectIcon } from "./ProjectContextActions";

type SidebarProps = {
  projects: Project[];
  selectedId: string | null;
  loading?: boolean;
  logos?: Record<string, string>;
  searchingIds?: string[];
  onSelect: (id: string) => void;
  onAdd: () => void;
  onOpenSettings: () => void;
  onOpenUpdates?: () => void;
  settingsActive?: boolean;
  onChangeIcon?: ChangeProjectIcon;
};

function ProjectStatusBadge({ badge }: { badge?: ProjectTaskBadge | null }) {
  if (!badge) return null;
  if (badge.status === "running") {
    return (
      <span
        role="status"
        aria-label={badge.label}
        title={badge.label}
        className="animate-enter ml-auto flex shrink-0 items-center text-muted-foreground"
      >
        <Loader2Icon aria-hidden="true" className="size-3.5 animate-spin" />
      </span>
    );
  }
  if (badge.status === "done") {
    return (
      <span
        role="status"
        aria-label={`Listo: ${badge.label}`}
        title={badge.label}
        className="animate-enter ml-auto flex shrink-0 items-center text-success"
      >
        <CheckIcon aria-hidden="true" className="size-4 stroke-[2.25]" />
      </span>
    );
  }
  return (
    <span
      role="status"
      aria-label={`Error: ${badge.label}`}
      title={badge.label}
      className="animate-enter ml-auto flex shrink-0 items-center text-destructive"
    >
      <AlertCircleIcon aria-hidden="true" className="size-3.5" />
    </span>
  );
}

export function Sidebar({
  projects,
  selectedId,
  loading = false,
  logos = {},
  searchingIds = [],
  onSelect,
  onAdd,
  onOpenSettings,
  onOpenUpdates = onOpenSettings,
  settingsActive,
  onChangeIcon,
}: SidebarProps) {
  const { resolvedTheme, setTheme } = useTheme();
  const dark = resolvedTheme !== "light";
  const [search, setSearch] = useState("");
  const navRef = useRef<HTMLElement | null>(null);
  const prevCountRef = useRef(projects.length);
  const previewProjectId = usePreviewStore((state) => state.projectId);
  const closePreview = usePreviewStore((state) => state.close);
  const tasks = useProjectTasksStore((state) => state.tasks);
  const updaterStatus = useAppUpdaterStore((state) => state.status);
  const availableVersion = useAppUpdaterStore((state) => state.availableVersion);
  const updateProgress = useAppUpdaterStore((state) => state.progress);
  const dismissedVersion = useAppUpdaterStore((state) => state.dismissedVersion);
  const showUpdatePrompt =
    Boolean(availableVersion) &&
    ((updaterStatus === "available" && dismissedVersion !== availableVersion) ||
      updaterStatus === "downloading" ||
      updaterStatus === "installing");
  const filter = projects.length > 1 ? search.trim().toLocaleLowerCase() : "";
  const visibleProjects = filter
    ? projects.filter(({ name, path, githubOwner, githubRepo }) =>
        [name, path, repoSegment(githubOwner, githubRepo)].some((value) =>
          value?.toLocaleLowerCase().includes(filter),
        ),
      )
    : projects;

  // Si se añade un proyecto nuevo mientras hay texto en el buscador, limpia el
  // filtro para que aparezca de inmediato en la barra lateral.
  useEffect(() => {
    if (projects.length > prevCountRef.current && search.trim()) {
      const selectedHidden =
        selectedId && !visibleProjects.some((item) => item.id === selectedId);
      if (selectedHidden) {
        setSearch("");
      }
    }
    prevCountRef.current = projects.length;
  }, [projects.length, selectedId, search, visibleProjects]);

  // Asegura que el proyecto activo (por ejemplo, recién añadido al final) sea
  // visible si la lista tiene scroll.
  useEffect(() => {
    if (!selectedId) return;
    const activeEl = navRef.current?.querySelector<HTMLElement>(
      '[aria-current="true"]',
    );
    activeEl?.scrollIntoView?.({ block: "nearest" });
  }, [selectedId, projects.length]);

  function projectMenu(project: Project, trigger: ReactElement) {
    return onChangeIcon ? (
      <ContextActions key={project.id} trigger={trigger} label={project.name}>
        <ProjectContextActions project={project} onChangeIcon={onChangeIcon} />
      </ContextActions>
    ) : <Fragment key={project.id}>{trigger}</Fragment>;
  }

  function sidebarMenu(trigger: ReactElement) {
    return (
      <ContextActions trigger={trigger} label={strings.sidebar.title}>
        <ContextAction onClick={onAdd}><PlusIcon aria-hidden="true" />{strings.sidebar.add}</ContextAction>
        <ContextAction onClick={onOpenSettings}><SettingsIcon aria-hidden="true" />{strings.sidebar.settings}</ContextAction>
        <ContextAction onClick={() => setTheme(dark ? "light" : "dark")}>
          {dark ? <SunIcon aria-hidden="true" /> : <MoonIcon aria-hidden="true" />}
          Cambiar tema
        </ContextAction>
      </ContextActions>
    );
  }

  // While the web preview is open the app chrome collapses to an icon rail,
  // leaving almost the whole window to the viewer.
  if (previewProjectId) {
    return sidebarMenu(
      <aside className="flex h-full w-14 shrink-0 flex-col items-center border-r border-sidebar-border bg-sidebar py-3 text-sidebar-foreground">
        <button
          type="button"
          onClick={closePreview}
          className="flex size-9 items-center justify-center rounded-lg border border-sidebar-border bg-sidebar-accent/60 transition-colors hover:bg-sidebar-accent focus-visible:outline-2 focus-visible:outline-ring"
          aria-label={strings.common.close}
          title={strings.common.close}
        >
          <BrandLogo className="size-[22px]" />
        </button>

        <div className="my-3 h-px w-6 bg-sidebar-border" aria-hidden="true" />

        <nav
          ref={navRef}
          aria-label={strings.sidebar.title}
          className="flex min-h-0 flex-1 flex-col items-center gap-1 overflow-y-auto"
        >
          {visibleProjects.map((project) => {
            const active = project.id === previewProjectId;
            const badge = tasks[project.id]?.badge ?? null;
            const missing = project.pathExists === false;
            const searching = missing && searchingIds.includes(project.id);
            const title = [
              project.name,
              missing
                ? searching
                  ? strings.sidebar.folderSearching
                  : strings.sidebar.folderMissing
                : null,
              badge?.label,
            ]
              .filter(Boolean)
              .join(" · ");
            return projectMenu(project,
              <button
                type="button"
                onClick={() => {
                  closePreview();
                  onSelect(project.id);
                }}
                aria-current={active ? "true" : undefined}
                aria-label={project.name}
                title={title}
                className={cn(
                  "relative flex aria-current:ring-1 aria-current:ring-inset aria-current:ring-primary size-9 shrink-0 items-center justify-center rounded-lg transition-colors focus-visible:outline-2 focus-visible:outline-ring",
                  active
                    ? "text-sidebar-accent-foreground"
                    : "text-muted-foreground hover:bg-sidebar-accent/50 hover:text-foreground",
                )}
              >
                <ProjectAvatar
                  name={project.name}
                  logo={logos[project.id]}
                  active={active}
                />
                {badge ? (
                  <span
                    aria-hidden="true"
                    className={cn(
                      "absolute right-1.5 top-1.5 size-2 rounded-full",
                      badge.status === "done" && "bg-success",
                      badge.status === "running" && "animate-pulse bg-primary",
                      badge.status === "error" && "bg-destructive",
                    )}
                  />
                ) : null}
                {missing ? (
                  searching ? (
                    <span
                      role="status"
                      aria-label={strings.sidebar.folderSearching}
                      title={strings.sidebar.folderSearching}
                      className="absolute -bottom-0.5 -right-0.5 grid size-4 place-items-center rounded-full bg-card text-muted-foreground ring-2 ring-sidebar"
                    >
                      <Loader2Icon aria-hidden="true" className="size-2.5 animate-spin" />
                    </span>
                  ) : (
                    <span
                      role="img"
                      aria-label={strings.sidebar.folderMissing}
                      title={strings.sidebar.folderMissing}
                      className="absolute -bottom-0.5 -right-0.5 grid size-4 place-items-center rounded-full bg-destructive text-destructive-foreground ring-2 ring-sidebar"
                    >
                      <XIcon aria-hidden="true" className="size-2.5 stroke-[3]" />
                    </span>
                  )
                ) : null}
              </button>
            );
          })}
          <button
            type="button"
            onClick={onAdd}
            aria-label={strings.sidebar.add}
            title={strings.sidebar.add}
            className="mt-1 flex size-9 shrink-0 items-center justify-center rounded-lg border border-dashed border-sidebar-border text-muted-foreground transition-colors hover:border-solid hover:bg-sidebar-accent/50 hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring"
          >
            <PlusIcon aria-hidden="true" className="size-4" />
          </button>
        </nav>

        <div className="mt-2 flex flex-col items-center gap-1 border-t border-sidebar-border pt-2">
          <Button
            variant="ghost"
            size="icon-sm"
            className="relative text-muted-foreground hover:text-foreground"
            onClick={showUpdatePrompt ? onOpenUpdates : onOpenSettings}
            aria-pressed={settingsActive}
            aria-label={strings.sidebar.settings}
            title={
              showUpdatePrompt && availableVersion
                ? strings.updater.sidebarUpdate.replace(
                    "{version}",
                    availableVersion,
                  )
                : strings.sidebar.settings
            }
          >
            <SettingsIcon aria-hidden="true" />
            {showUpdatePrompt ? (
              <span
                aria-hidden="true"
                className="absolute right-1.5 top-1.5 size-2 rounded-full bg-primary"
              />
            ) : null}
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            className="text-muted-foreground hover:text-foreground"
            onClick={() => setTheme(dark ? "light" : "dark")}
            aria-label="Cambiar tema"
            title="Cambiar tema"
          >
            {dark ? <SunIcon aria-hidden="true" /> : <MoonIcon aria-hidden="true" />}
          </Button>
        </div>
      </aside>
    );
  }

  return sidebarMenu(
    <aside className="flex h-full w-56 shrink-0 flex-col border-r border-sidebar-border bg-sidebar text-sidebar-foreground xl:w-64">
      <header className="flex items-center justify-between gap-2 px-3.5 py-3.5">
        <div className="flex min-w-0 items-center gap-2.5">
          <BrandLogo className="size-8" />
          <h1 className="truncate font-heading text-lg font-semibold leading-none tracking-tight">
            {strings.appName}
          </h1>
        </div>
        <div className="flex shrink-0 items-center gap-0.5">
          <Button
            variant="ghost"
            size="icon-sm"
            className="size-7 text-muted-foreground hover:text-foreground aria-pressed:bg-primary/10 aria-pressed:text-primary"
            onClick={onOpenSettings}
            aria-pressed={settingsActive}
            aria-label={strings.sidebar.settings}
            title={strings.sidebar.settings}
          >
            <SettingsIcon aria-hidden="true" className="size-3.5" />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            className="size-7 text-muted-foreground hover:text-foreground"
            onClick={() => setTheme(dark ? "light" : "dark")}
            aria-label="Cambiar tema"
            title="Cambiar tema"
          >
            {dark ? (
              <SunIcon aria-hidden="true" className="size-3.5" />
            ) : (
              <MoonIcon aria-hidden="true" className="size-3.5" />
            )}
          </Button>
        </div>
      </header>

      {projects.length > 1 ? (
        <div className="px-3 pb-3">
          <div className="relative">
            <SearchIcon
              aria-hidden="true"
              className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground"
            />
            <Input
              type="search"
              aria-label={strings.sidebar.search}
              placeholder={strings.sidebar.search}
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              className="h-9 rounded-lg border-transparent bg-card pl-8 text-[13px]"
            />
          </div>
        </div>
      ) : null}

      <ScrollArea className="min-h-0 flex-1">
        <nav ref={navRef} className="px-2.5 pb-4" aria-label={strings.sidebar.title}>
          <div className="mb-1.5 flex items-center justify-between px-2">
            <span className="flex items-center gap-1.5 text-[11px] font-medium text-muted-foreground">
              {strings.sidebar.title}
              <span className="font-mono text-[10px] tabular-nums opacity-75">
                {visibleProjects.length}
              </span>
            </span>
            <Button
              variant="ghost"
              size="icon-xs"
              className="size-6 text-muted-foreground hover:text-foreground"
              onClick={onAdd}
              aria-label={strings.sidebar.add}
              title={strings.sidebar.add}
            >
              <PlusIcon aria-hidden="true" className="size-3.5" />
            </Button>
          </div>

          {loading ? (
            <div className="space-y-1 px-1 py-1">
              <div className="h-10 animate-pulse rounded-lg bg-sidebar-accent/60" />
              <div className="h-10 animate-pulse rounded-lg bg-sidebar-accent/40" />
              <div className="h-10 animate-pulse rounded-lg bg-sidebar-accent/20" />
            </div>
          ) : null}

          {!loading && projects.length === 0 ? (
            <p className="px-2 pt-1 text-xs text-muted-foreground">{strings.sidebar.empty}</p>
          ) : null}
          {filter && visibleProjects.length === 0 ? (
            <p role="status" className="px-2 pt-1 text-xs text-muted-foreground">
              {strings.sidebar.noMatches}
            </p>
          ) : null}

          <div className="space-y-0.5">
            {visibleProjects.map((project) => {
              const active = project.id === selectedId;
              const badge = tasks[project.id]?.badge ?? null;
              const missing = project.pathExists === false;
              const searching = missing && searchingIds.includes(project.id);
              const subtitle =
                repoSegment(project.githubOwner, project.githubRepo) ??
                compactPath(project.path);
              return projectMenu(project,
                <button
                  type="button"
                  onClick={() => onSelect(project.id)}
                  aria-current={active ? "true" : undefined}
                  title={
                    missing
                      ? `${project.name} · ${
                          searching
                            ? strings.sidebar.folderSearching
                            : strings.sidebar.folderMissing
                        }`
                      : project.name
                  }
                  className={cn(
                    "relative flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left transition-colors focus-visible:outline-2 focus-visible:outline-ring",
                    active
                      ? "bg-sidebar-accent text-sidebar-accent-foreground"
                      : "text-sidebar-foreground/85 hover:bg-sidebar-accent/45 hover:text-sidebar-foreground",
                  )}
                >
                  <ProjectAvatar
                    name={project.name}
                    logo={logos[project.id]}
                    active={active}
                    className="size-7 rounded-md text-[10px]"
                  />
                  <span className="min-w-0 flex-1">
                    <span
                      className={cn(
                        "block truncate text-[13px] leading-snug",
                        active ? "font-semibold" : "font-medium",
                      )}
                      title={project.name}
                    >
                      {project.name}
                    </span>
                    <span
                      className={cn(
                        "mt-0.5 block truncate text-[11px] text-muted-foreground",
                        missing && "text-destructive/80",
                      )}
                      title={subtitle}
                    >
                      {subtitle}
                    </span>
                  </span>
                  <span className="ml-auto flex shrink-0 items-center gap-1.5">
                    {missing ? (
                      searching ? (
                        <span
                          role="status"
                          aria-label={strings.sidebar.folderSearching}
                          title={strings.sidebar.folderSearching}
                          className="flex items-center text-muted-foreground"
                        >
                          <Loader2Icon aria-hidden="true" className="size-4 animate-spin" />
                        </span>
                      ) : (
                        <span
                          role="img"
                          aria-label={strings.sidebar.folderMissing}
                          title={strings.sidebar.folderMissing}
                          className="flex items-center text-destructive"
                        >
                          <XCircleIcon aria-hidden="true" className="size-4" />
                        </span>
                      )
                    ) : null}
                    <ProjectStatusBadge key={badge?.status} badge={badge} />
                  </span>
                </button>
              );
            })}
          </div>
        </nav>
      </ScrollArea>

      {showUpdatePrompt && availableVersion ? (
        <div className="px-2.5 pb-2.5 pt-1">
          <button
            type="button"
            onClick={onOpenUpdates}
            className="flex w-full items-center gap-2 rounded-lg bg-primary/12 px-2.5 py-2 text-left text-[12px] font-medium text-foreground transition-colors hover:bg-primary/20 focus-visible:outline-2 focus-visible:outline-ring"
          >
            {updaterStatus === "downloading" ||
            updaterStatus === "installing" ? (
              <Loader2Icon
                aria-hidden="true"
                className="size-3.5 shrink-0 animate-spin text-primary"
              />
            ) : (
              <ArrowDownToLineIcon
                aria-hidden="true"
                className="size-3.5 shrink-0 text-primary"
              />
            )}
            <span className="min-w-0 flex-1 truncate">
              {updaterStatus === "downloading" || updaterStatus === "installing"
                ? strings.updater.sidebarDownloading.replace(
                    "{version}",
                    availableVersion,
                  )
                : strings.updater.sidebarUpdate.replace(
                    "{version}",
                    availableVersion,
                  )}
            </span>
            {updaterStatus === "downloading" && updateProgress !== null ? (
              <span className="font-mono text-[11px] tabular-nums text-muted-foreground">
                {updateProgress}%
              </span>
            ) : null}
          </button>
        </div>
      ) : null}
    </aside>
  );
}
