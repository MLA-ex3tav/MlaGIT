import { useEffect } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { ProviderIcon } from "@/components/brand-icon";
import { ErrorState, LoadingState } from "@/components/state";
import type { DeployCard, DeployState, Project } from "@/lib/bindings";
import { formatDateTime, providerLabels } from "@/lib/format";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { providerKeys, useDeploys } from "./hooks";

const stateTone: Record<DeployState, string> = {
  success: "border-emerald-500/40 bg-emerald-500/10 text-emerald-400",
  building: "border-amber-500/40 bg-amber-500/10 text-amber-400",
  queued: "border-sky-500/40 bg-sky-500/10 text-sky-400",
  failed: "border-red-500/40 bg-red-500/10 text-red-400",
  canceled: "border-border bg-muted/40 text-muted-foreground",
  unknown: "border-border bg-muted/40 text-muted-foreground",
};

const stateLabel: Record<DeployState, string> = {
  success: strings.deploys.success,
  building: strings.deploys.building,
  queued: strings.deploys.queued,
  failed: strings.deploys.failed,
  canceled: strings.deploys.canceled,
  unknown: strings.deploys.unknown,
};

const notifiedFailures = new Set<string>();

async function notifyFailure(card: DeployCard) {
  const key = `${card.provider}:${
    card.commitSha ?? card.createdAt ?? card.externalLabel ?? "unknown"
  }`;
  if (notifiedFailures.has(key)) return;
  notifiedFailures.add(key);

  const title = `${providerLabels[card.provider]}: ${strings.deploys.failedNotification}`;
  const body = card.commitMessage ?? card.externalLabel ?? "";
  toast.error(title);

  try {
    let granted = await isPermissionGranted();
    if (!granted) {
      granted = (await requestPermission()) === "granted";
    }
    if (granted) sendNotification({ title, body });
  } catch {
    // La notificación del sistema es opcional; el toast ya avisó.
  }
}

function DeployTile({ card }: { card: DeployCard }) {
  const createdAt = card.createdAt ? formatDateTime(card.createdAt) : null;
  const checkedAt = card.checkedAt
    ? `${strings.deploys.checked} ${formatDateTime(card.checkedAt)}`
    : null;

  return (
    <article className="rounded-xl bg-muted/20 p-4">
      <header className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <ProviderIcon provider={card.provider} />
            <h3 className="text-sm font-semibold">
              {providerLabels[card.provider]}
            </h3>
          </div>
          <p className="truncate text-xs text-muted-foreground">
            {card.externalLabel ?? "—"}
          </p>
        </div>
        <span
          className={cn(
            "shrink-0 rounded-full border px-2 py-0.5 text-[10px] uppercase tracking-wide",
            stateTone[card.state],
          )}
        >
          {stateLabel[card.state]}
        </span>
      </header>

      {!card.configured ? (
        <p className="mt-3 text-sm text-muted-foreground">
          {strings.deploys.notConfigured}
        </p>
      ) : null}

      {card.error ? (
        <p className="mt-3 text-sm text-destructive">{card.error}</p>
      ) : null}

      {card.configured && !card.error ? (
        <div className="mt-3 space-y-1">
          {card.commitSha ? (
            <p className="truncate font-mono text-xs">
              {card.commitSha.slice(0, 7)}{" "}
              <span className="font-sans text-muted-foreground">
                {card.commitMessage ?? ""}
              </span>
            </p>
          ) : null}
          <p className="text-xs text-muted-foreground">
            {[createdAt, checkedAt].filter(Boolean).join(" · ")}
          </p>
        </div>
      ) : null}

      <footer className="mt-3 flex gap-2">
        {card.deployUrl ? (
          <Button
            size="xs"
            onClick={() => void openUrl(card.deployUrl as string)}
          >
            {strings.deploys.openDeploy}
          </Button>
        ) : null}
        {card.webUrl ? (
          <Button
            size="xs"
            variant="outline"
            onClick={() => void openUrl(card.webUrl as string)}
          >
            {strings.deploys.panel}
          </Button>
        ) : null}
      </footer>
    </article>
  );
}

export function DeploysTab({ project }: { project: Project }) {
  const deploys = useDeploys(project.id);
  const queryClient = useQueryClient();

  useEffect(() => {
    for (const card of deploys.data ?? []) {
      if (card.state === "failed" && !card.error) {
        void notifyFailure(card);
      }
    }
  }, [deploys.data]);

  return (
    <div className="h-full overflow-auto p-6">
      <div className="mb-4 flex items-center justify-between">
        <h2 className="text-sm font-medium">{strings.deploys.title}</h2>
        <Button
          size="xs"
          variant="outline"
          onClick={() =>
            void queryClient.invalidateQueries({
              queryKey: providerKeys.deploys(project.id),
            })
          }
        >
          {strings.deploys.refresh}
        </Button>
      </div>

      {deploys.isLoading ? <LoadingState /> : null}
      {deploys.isError ? (
        <ErrorState
          error={deploys.error}
          onRetry={() => void deploys.refetch()}
          className="mb-4"
        />
      ) : null}

      {deploys.data && deploys.data.length === 0 ? (
        <div className="space-y-1">
          <p className="text-sm text-muted-foreground">
            {strings.deploys.empty}
          </p>
          <p className="text-xs text-muted-foreground">
            {strings.deploys.emptyHint}
          </p>
        </div>
      ) : null}

      <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
        {deploys.data?.map((card) => (
          <DeployTile key={card.provider} card={card} />
        ))}
      </div>
    </div>
  );
}
