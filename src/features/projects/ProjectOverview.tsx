import type { Project } from "@/lib/bindings";
import { compactPath, providerLabels, repoSegment } from "@/lib/format";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { PublishPanel } from "@/features/publish/PublishPanel";
import { useDetections } from "@/features/projects/hooks";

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

export function ProjectOverview({ project }: { project: Project }) {
  const { data: detections = [] } = useDetections(project.id);

  return (
    <section className="h-full overflow-auto p-6">
      <div className="mb-6">
        <PublishPanel project={project} />
      </div>

      <div className="grid gap-3 sm:grid-cols-2">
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
        <Info
          label="Ubicación"
          value={repoSegment(project.githubOwner, project.githubRepo) ?? compactPath(project.path)}
          mono
          className="sm:col-span-2"
        />
      </div>

      <div className="mt-6">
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
