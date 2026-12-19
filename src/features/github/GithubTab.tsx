import { useState } from "react";

import { ErrorState, LoadingState } from "@/components/state";
import { useGithubConnection } from "@/features/projects/hooks";
import type { Project, RateLimit } from "@/lib/bindings";
import { formatDateTime, repoSegment } from "@/lib/format";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { ActionsPanel } from "./ActionsPanel";
import { PullsPanel } from "./PullsPanel";
import { ReleasesPanel } from "./ReleasesPanel";
import { useRateLimit } from "./hooks";

type Section = "pulls" | "actions" | "releases";

const sections: Array<{ id: Section; label: string }> = [
  { id: "pulls", label: strings.github.pulls },
  { id: "actions", label: strings.github.actions },
  { id: "releases", label: strings.github.releases },
];

function RateBadge({ rate }: { rate: RateLimit | null | undefined }) {
  if (!rate) return null;
  const low = rate.remaining < rate.limit * 0.1;
  return (
    <span
      title={`${strings.github.rateReset}: ${formatDateTime(rate.resetAt)}`}
      className={cn(
        "font-mono text-[10.5px] tabular-nums text-muted-foreground",
        low && "text-destructive",
      )}
    >
      {strings.github.rateLimit} {rate.remaining}/{rate.limit}
    </span>
  );
}

export function GithubTab({ project }: { project: Project }) {
  const connection = useGithubConnection();
  const rate = useRateLimit();
  const [section, setSection] = useState<Section>("pulls");

  const repoFullName = repoSegment(project.githubOwner, project.githubRepo);

  if (!repoFullName) {
    return (
      <p className="p-7 text-[13px] text-muted-foreground">
        {strings.github.notLinked}
      </p>
    );
  }

  if (connection.isLoading) {
    return <LoadingState className="p-7" />;
  }

  if (connection.isError) {
    return (
      <ErrorState
        error={connection.error}
        onRetry={() => void connection.refetch()}
        className="m-7"
      />
    );
  }

  if (connection.data === null) {
    return (
      <p className="p-7 text-[13px] text-muted-foreground">
        {strings.github.connectHint}
      </p>
    );
  }

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <header className="flex items-center justify-between gap-3 border-b border-border/80 px-6 py-2 xl:px-8">
        <div
          role="tablist"
          aria-label={strings.tabs.github}
          className="flex gap-1 overflow-x-auto"
        >
          {sections.map((item) => (
            <button
              key={item.id}
              type="button"
              role="tab"
              aria-selected={section === item.id}
              onClick={() => setSection(item.id)}
              className={cn(
                "shrink-0 rounded-md px-3 py-2 text-[12.5px] font-medium text-muted-foreground transition-colors hover:text-foreground",
                section === item.id && "bg-primary/10 text-primary",
              )}
            >
              {item.label}
            </button>
          ))}
        </div>
        <RateBadge rate={rate.data} />
      </header>

      <div key={section} className="workspace-panel">
        {section === "pulls" ? <PullsPanel project={project} /> : null}
        {section === "actions" ? <ActionsPanel project={project} /> : null}
        {section === "releases" ? <ReleasesPanel project={project} /> : null}
      </div>
    </div>
  );
}
