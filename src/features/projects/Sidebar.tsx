import { PlusIcon, SettingsIcon } from "lucide-react";

import { Button } from "@/components/ui/button";
import { ScrollArea } from "@/components/ui/scroll-area";
import type { Project } from "@/lib/bindings";
import { compactPath, repoSegment } from "@/lib/format";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

type SidebarProps = {
  projects: Project[];
  selectedId: string | null;
  loading?: boolean;
  onSelect: (id: string) => void;
  onAdd: () => void;
  onOpenSettings: () => void;
};

export function Sidebar({
  projects,
  selectedId,
  loading = false,
  onSelect,
  onAdd,
  onOpenSettings,
}: SidebarProps) {
  return (
    <aside className="flex h-full w-72 shrink-0 flex-col border-r border-sidebar-border bg-sidebar text-sidebar-foreground">
      <div className="flex items-center justify-between px-4 py-3">
        <h1 className="font-heading text-lg font-semibold tracking-tight">
          {strings.appName}
        </h1>
        <Button
          variant="ghost"
          size="icon-sm"
          onClick={onAdd}
          aria-label={strings.sidebar.add}
        >
          <PlusIcon />
        </Button>
      </div>

      <ScrollArea className="flex-1">
        <nav
          className="flex flex-col gap-1 px-2 pb-2"
          aria-label={strings.sidebar.title}
        >
          {loading ? (
            <p className="px-3 py-6 text-sm text-muted-foreground">…</p>
          ) : null}
          {!loading && projects.length === 0 ? (
            <p className="px-3 py-6 text-sm text-muted-foreground">
              {strings.sidebar.empty}
            </p>
          ) : null}

          {projects.map((project) => {
            const active = project.id === selectedId;
            const subtitle =
              repoSegment(project.githubOwner, project.githubRepo) ??
              compactPath(project.path);
            return (
              <button
                key={project.id}
                type="button"
                onClick={() => onSelect(project.id)}
                aria-current={active ? "true" : undefined}
                className={cn(
                  "relative rounded-md px-3 py-2 text-left transition-colors hover:bg-sidebar-accent",
                  active && "bg-sidebar-accent text-sidebar-accent-foreground",
                )}
              >
                {active ? (
                  <span className="absolute left-0 top-1/2 h-6 w-0.5 -translate-y-1/2 rounded-full bg-primary" />
                ) : null}
                <span className="block truncate text-sm font-medium">
                  {project.name}
                </span>
                <span className="block truncate text-xs text-muted-foreground">
                  {subtitle}
                </span>
              </button>
            );
          })}
        </nav>
      </ScrollArea>

      <div className="border-t border-sidebar-border p-2">
        <Button
          variant="ghost"
          className="w-full justify-start gap-2"
          onClick={onOpenSettings}
        >
          <SettingsIcon />
          {strings.sidebar.settings}
        </Button>
      </div>
    </aside>
  );
}
