import { Trash2Icon } from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import type { Project } from "@/lib/bindings";
import { toAppError } from "@/lib/api";
import { compactPath, providerLabels, repoSegment } from "@/lib/format";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { useDetections, useRemoveProject } from "./hooks";

function Info({
  label,
  value,
  mono,
  className,
}: {
  label: string;
  value: string;
  mono?: boolean;
  className?: string;
}) {
  return (
    <div className={cn("rounded-lg border bg-card p-3", className)}>
      <div className="text-xs uppercase tracking-wide text-muted-foreground">
        {label}
      </div>
      <div
        className={cn(
          "mt-1 truncate text-sm",
          mono && "font-mono text-xs sm:text-sm",
        )}
        title={value}
      >
        {value}
      </div>
    </div>
  );
}

export function ProjectOverview({
  project,
  onRemoved,
}: {
  project: Project;
  onRemoved: () => void;
}) {
  const { data: detections = [] } = useDetections(project.id);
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
    <section className="flex h-full flex-col overflow-auto">
      <header className="flex items-start justify-between gap-4 border-b px-6 py-4">
        <div className="min-w-0">
          <h2 className="truncate font-heading text-xl font-semibold">
            {project.name}
          </h2>
          <p className="truncate text-sm text-muted-foreground">
            {repoSegment(project.githubOwner, project.githubRepo) ??
              compactPath(project.path)}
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
      </header>

      <div className="grid gap-3 p-6 sm:grid-cols-2">
        <Info
          label={strings.overview.remote}
          value={project.remoteUrl ?? strings.overview.noRemote}
          mono
        />
        <Info
          label={strings.overview.branch}
          value={project.defaultBranch ?? "—"}
          mono
        />
        <Info
          label={strings.overview.path}
          value={project.path}
          mono
          className="sm:col-span-2"
        />
      </div>

      <div className="px-6 pb-6">
        <h3 className="mb-2 text-sm font-medium">
          {strings.overview.providers}
        </h3>
        {detections.length === 0 ? (
          <p className="text-sm text-muted-foreground">
            {strings.overview.noProviders}
          </p>
        ) : (
          <ul className="flex flex-wrap gap-2">
            {detections.map((detection) => (
              <li
                key={`${detection.provider}-${detection.sourceFile}`}
                className="flex items-center gap-2 rounded-full border bg-muted/40 px-3 py-1 text-xs"
              >
                <span className="font-medium">
                  {providerLabels[detection.provider]}
                </span>
                <span className="text-muted-foreground">
                  {detection.externalLabel ??
                    (detection.confidence === "exact"
                      ? detection.externalId
                      : strings.overview.pending)}
                </span>
              </li>
            ))}
          </ul>
        )}
      </div>
    </section>
  );
}
