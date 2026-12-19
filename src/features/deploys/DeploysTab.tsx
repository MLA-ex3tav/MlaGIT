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
import { CancelDeploymentButton } from "./CancelDeploymentButton";

const stateTone: Record<DeployState, string> = {
  success: "text-success",
  building: "text-warning",
  queued: "text-info",
  failed: "text-destructive",
  canceled: "text-muted-foreground",
  unknown: "text-muted-foreground",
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

function DeployTile({ card, projectId }: { card: DeployCard; projectId: string }) {
  const createdAt = card.createdAt ? formatDateTime(card.createdAt) : null;
  const checkedAt = card.checkedAt
    ? `${strings.deploys.checked} ${formatDateTime(card.checkedAt)}`
    : null;

  return (
    <article className="grid gap-4 rounded-xl border border-border bg-card p-4 transition-colors hover:bg-accent/50 md:grid-cols-[190px_minmax(0,1fr)_auto] md:items-center">
      <header className="flex min-w-0 items-start gap-2.5">
        <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary">
          <ProviderIcon provider={card.provider} className="size-4" />
        </span>
        <div className="min-w-0">
          <h3 className="text-[13px] font-medium leading-tight">
            {providerLabels[card.provider]}
          </h3>
          <p className="mt-0.5 truncate font-mono text-[10.5px] text-muted-foreground">
            {card.externalLabel ?? "—"}
          </p>
        </div>
      </header>

      <div className="min-w-0 space-y-1">
        <p
          title={checkedAt ?? undefined}
          className={cn(
            "flex items-center gap-1.5 text-[11.5px]",
            stateTone[card.state],
          )}
        >
          <span className="size-1.5 rounded-full bg-current" />
          {stateLabel[card.state]}
          {createdAt ? (
            <span className="text-muted-foreground">· {createdAt}</span>
          ) : null}
        </p>

        {!card.configured ? (
          <p className="text-[12px] text-muted-foreground">
            {strings.deploys.notConfigured}
          </p>
        ) : null}

        {card.error ? (
          <p className="text-[12px] text-destructive">{card.error}</p>
        ) : null}

        {card.configured && !card.error ? (
          <>
            {card.commitSha ? (
              <p className="truncate text-[12px]">
                <span className="font-mono text-muted-foreground">
                  {card.commitSha.slice(0, 7)}
                </span>{" "}
                <span className="text-muted-foreground">
                  {card.commitMessage ?? ""}
                </span>
              </p>
            ) : null}
          </>
        ) : null}
      </div>

      <footer className="flex gap-2 md:justify-end">
        {card.cancelId ? (
          <CancelDeploymentButton key={card.cancelId} projectId={projectId} provider={card.provider} deploymentId={card.cancelId} />
        ) : null}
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
    <div className="h-full overflow-auto">
      <div className="w-full animate-enter px-6 py-6 xl:px-8">
        <div className="flex items-center justify-between gap-4 pb-1">
          <span className="font-mono text-[11px] tabular-nums text-muted-foreground">
            {deploys.data
              ? `${deploys.data.length} ${deploys.data.length === 1 ? "proveedor" : "proveedores"}`
              : ""}
          </span>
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

        {deploys.isLoading ? <LoadingState className="py-6" /> : null}
        {deploys.isError ? (
          <ErrorState
            error={deploys.error}
            onRetry={() => void deploys.refetch()}
            className="my-4"
          />
        ) : null}

        {deploys.data && deploys.data.length === 0 ? (
          <div className="py-10">
            <p className="text-[13px] text-muted-foreground">
              {strings.deploys.empty}
            </p>
          </div>
        ) : null}

        {deploys.data && deploys.data.length > 0 ? (
          <div className="mt-4 space-y-3">
            {deploys.data.map((card) => (
              <DeployTile key={card.provider} card={card} projectId={project.id} />
            ))}
          </div>
        ) : null}
      </div>
    </div>
  );
}
