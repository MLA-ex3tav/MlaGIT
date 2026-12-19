import type { Project } from "@/lib/bindings";
import { providerLabels } from "@/lib/format";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { PublishPanel } from "@/features/publish/PublishPanel";
import { useDetections } from "@/features/projects/hooks";
import { VaultPanel } from "@/features/vault/VaultPanel";
import { ProviderIcon } from "@/components/brand-icon";
import { Disclosure } from "@/components/ui/disclosure";

function Info({
  label,
  value,
  mono,
}: {
  label: string;
  value: string;
  mono?: boolean;
}) {
  return (
    <div className="grid grid-cols-[92px_minmax(0,1fr)] items-baseline gap-4 border-b border-border/50 py-2 last:border-b-0">
      <dt className="text-[11.5px] text-muted-foreground">{label}</dt>
      <dd
        className={cn(
          "truncate text-[12.5px]",
          mono && "font-mono text-[11.5px]",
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
  const branch = project.defaultBranch ?? "—";
  const summary =
    detections.length > 0
      ? `${branch} · ${detections.length} ${
          detections.length === 1 ? "proveedor" : "proveedores"
        }`
      : branch;

  return (
    <section className="flex h-full flex-col overflow-hidden">
      <div className="min-h-0 flex-1 overflow-auto">
        <div className="w-full px-6 py-6 xl:px-8">
          <PublishPanel
            project={project}
            detailsSlot={
              <>
                <VaultPanel project={project} />
                <Disclosure
                  className="bg-card"
                  title={strings.overview.details}
                  summary={summary}
                >
                <dl>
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
                  />
                </dl>

                <div className="mt-4">
                  <p className="text-[11px] text-muted-foreground">
                    {strings.overview.providers}
                  </p>
                  {detections.length === 0 ? (
                    <p className="mt-1.5 text-[12.5px] text-muted-foreground">
                      {strings.overview.noProviders}
                    </p>
                  ) : (
                    <ul className="mt-1.5 space-y-1.5">
                      {detections.map((detection) => (
                        <li
                          key={`${detection.provider}-${detection.sourceFile}`}
                          className="flex min-w-0 items-center gap-2 text-[12.5px]"
                        >
                          <ProviderIcon
                            provider={detection.provider}
                            className="size-3.5 text-muted-foreground"
                          />
                          <span className="font-medium">
                            {providerLabels[detection.provider]}
                          </span>
                          <span className="truncate font-mono text-[10.5px] text-muted-foreground">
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
              </Disclosure>
              </>
            }
          />
        </div>
      </div>
    </section>
  );
}
