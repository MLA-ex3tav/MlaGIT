import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";

import { Button } from "@/components/ui/button";
import { GithubLogo } from "@/components/brand-icon";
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
        "rounded-full border px-2 py-0.5 text-xs text-muted-foreground",
        low && "border-destructive/40 text-destructive",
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
      <p className="p-6 text-sm text-muted-foreground">
        {strings.github.notLinked}
      </p>
    );
  }

  if (connection.isLoading) {
    return <LoadingState className="p-6" />;
  }

  if (connection.isError) {
    return (
      <ErrorState
        error={connection.error}
        onRetry={() => void connection.refetch()}
        className="m-6"
      />
    );
  }

  if (connection.data === null) {
    return (
      <p className="p-6 text-sm text-muted-foreground">
        {strings.github.connectHint}
      </p>
    );
  }

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <header className="flex flex-wrap items-center gap-2 border-b px-4 py-2">
        <Button
          size="xs"
          variant="ghost"
          className="gap-1.5 font-mono"
          onClick={() => void openUrl(`https://github.com/${repoFullName}`)}
        >
          <GithubLogo className="size-3.5" />
          {repoFullName}
        </Button>
        <RateBadge rate={rate.data} />

        <div
          role="tablist"
          aria-label={strings.tabs.github}
          className="ml-auto flex gap-1"
        >
          {sections.map((item) => (
            <button
              key={item.id}
              type="button"
              role="tab"
              aria-selected={section === item.id}
              onClick={() => setSection(item.id)}
              className={cn(
                "rounded-md px-2.5 py-1 text-xs text-muted-foreground hover:bg-accent",
                section === item.id && "bg-accent text-foreground",
              )}
            >
              {item.label}
            </button>
          ))}
        </div>
      </header>

      <div className="min-h-0 flex-1 overflow-hidden">
        {section === "pulls" ? <PullsPanel project={project} /> : null}
        {section === "actions" ? <ActionsPanel project={project} /> : null}
        {section === "releases" ? <ReleasesPanel project={project} /> : null}
      </div>
    </div>
  );
}
