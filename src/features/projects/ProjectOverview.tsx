import type { Project } from "@/lib/bindings";
import { providerLabels } from "@/lib/format";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { PublishPanel } from "@/features/publish/PublishPanel";
import { useDetections } from "@/features/projects/hooks";
import { ProviderIcon } from "@/components/brand-icon";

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
    <div className={cn("min-w-0", className)}>
      <dt className="text-[10px] uppercase tracking-wide text-muted-foreground">
        {label}
      </dt>
      <dd
        className={cn(
          "mt-0.5 truncate text-sm",
          mono && "font-mono text-xs sm:text-sm",
        )}
        title={value}
      >
        {value}
      </dd>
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

      <div className="grid gap-x-8 gap-y-4 sm:grid-cols-2">
        <Info
          label={strings.overview.remote}
          value={project.remoteUrl ?? strings.overview.noRemote}
          mono
          className="sm:col-span-2"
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
                <ProviderIcon
                  provider={detection.provider}
                  className="size-3"
                />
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
