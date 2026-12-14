import { useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  CheckIcon,
  ChevronRightIcon,
  CircleCheckIcon,
  GitBranchIcon,
  KeyRoundIcon,
  PlayIcon,
  ShieldCheckIcon,
  TriangleAlertIcon,
  XIcon,
} from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Disclosure } from "@/components/ui/disclosure";
import { ProviderIcon } from "@/components/brand-icon";
import { CancelDeploymentButton } from "@/features/deploys/CancelDeploymentButton";
import { providerKeys } from "@/features/deploys/hooks";
import type { DeployCard, PreflightReport } from "@/lib/bindings";
import { api, toAppError } from "@/lib/api";
import { formatDateTime, providerLabels } from "@/lib/format";
import { notifyOpenError } from "@/lib/notify";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

const stateTone: Record<string, string> = {
  success: "text-success",
  building: "text-warning",
  queued: "text-info",
  failed: "text-destructive",
  canceled: "text-muted-foreground",
  unknown: "text-muted-foreground",
};

function deployStateLabel(card: DeployCard) {
  const labels = strings.deploys;
  return (
    labels[card.state as keyof typeof labels] ?? labels.unknown
  );
}

export function WebDeployHistory({ projectId, watchUntil }: { projectId: string; watchUntil: number }) {
  const deploys = useQuery({
    queryKey: providerKeys.history(projectId),
    queryFn: () => api.providersDeployHistory(projectId),
    refetchInterval: (query) =>
      Date.now() < watchUntil || query.state.data?.some((card) => card.cancelId) ? 5_000 : 300_000,
  });
  const cards = (deploys.data ?? []).filter((card) => card.configured && !card.error);
  const issues = (deploys.data ?? []).filter((card) => !card.configured || card.error);

  return (
    <section className="space-y-2">
      <h3 className="text-[13px] font-medium">
        {strings.publish.deployHistory}
      </h3>
      {deploys.isLoading ? (
        <div className="h-14 animate-pulse rounded-lg border border-border bg-card" />
      ) : deploys.isError ? (
        <p className="text-[12px] text-warning">{toAppError(deploys.error).message}</p>
      ) : cards.length === 0 && issues.length === 0 ? (
        <p className="text-[12px] text-muted-foreground">
          {strings.publish.deployHistoryEmpty}
        </p>
      ) : cards.length > 0 ? (
        <ul className="divide-y divide-border/60 overflow-hidden rounded-lg border border-border bg-card">
          {cards.map((card, index) => {
            const url = card.deployUrl ?? card.webUrl;
            return (
              <li
                key={`${card.provider}:${card.deployUrl ?? card.createdAt}:${index}`}
                className="flex items-center gap-3 px-3 py-2.5"
              >
                <ProviderIcon
                  provider={card.provider}
                  className="size-3.5 shrink-0 text-muted-foreground"
                />
                <div className="min-w-0 flex-1">
                  <p className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[12px]">
                    <span className="font-medium">
                      {providerLabels[card.provider]}
                    </span>
                    <span
                      className={cn(
                        "flex items-center gap-1 text-[11px]",
                        stateTone[card.state],
                      )}
                    >
                      <span className="size-1.5 rounded-full bg-current" />
                      {deployStateLabel(card)}
                    </span>
                    {card.createdAt ? (
                      <span className="text-[10.5px] text-muted-foreground">
                        {formatDateTime(card.createdAt)}
                      </span>
                    ) : null}
                  </p>
                  {card.commitSha ? (
                    <p className="truncate text-[10.5px] text-muted-foreground">
                      <span className="font-mono">
                        {card.commitSha.slice(0, 7)}
                      </span>{" "}
                      {card.commitMessage ?? ""}
                    </p>
                  ) : null}
                </div>
                {url ? (
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() => void openUrl(url).catch(notifyOpenError)}
                  >
                    {strings.deploys.openDeploy}
                  </Button>
                ) : null}
                {card.cancelId ? (
                  <CancelDeploymentButton key={card.cancelId} projectId={projectId} provider={card.provider} deploymentId={card.cancelId} />
                ) : null}
              </li>
            );
          })}
        </ul>
      ) : null}
      {issues.map((card) => (
        <p key={card.provider} className="text-[11px] text-warning">
          {card.error ?? `${providerLabels[card.provider]} · ${strings.publish.deployHistoryToken}`}
        </p>
      ))}
    </section>
  );
}

export function WebPreflight({ projectId }: { projectId: string }) {
  const [report, setReport] = useState<PreflightReport | null>(null);
  const run = useMutation({
    mutationFn: () => api.webPreflight(projectId),
    meta: { silent: true },
    onMutate: () => setReport(null),
    onSuccess: setReport,
    onError: (error) => toast.error(toAppError(error).message),
  });

  return (
    <section className="space-y-2.5 rounded-xl border border-border bg-card p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0">
          <h3 className="flex items-center gap-1.5 font-heading text-[13px] font-semibold">
            <ShieldCheckIcon aria-hidden="true" className="size-4" />
            {strings.publish.preflightTitle}
          </h3>
          <p className="mt-0.5 text-[11px] text-muted-foreground">
            {strings.publish.preflightHint}
          </p>
        </div>
        <Button
          size="sm"
          variant="outline"
          onClick={() => run.mutate()}
          disabled={run.isPending}
        >
          {run.isPending ? (
            <span className="size-3 animate-spin rounded-full border border-current border-t-transparent" />
          ) : (
            <PlayIcon aria-hidden="true" />
          )}
          {run.isPending
            ? strings.publish.preflightRunning
            : strings.publish.preflightRun}
        </Button>
      </div>

      {report ? (
        <div className="animate-enter space-y-2 border-t border-border/60 pt-2.5">
          <p
            className={cn(
              "flex items-center gap-1.5 text-[12px] font-medium",
              report.ok ? "text-success" : "text-destructive",
            )}
          >
            {report.ok ? (
              <CircleCheckIcon aria-hidden="true" className="size-3.5" />
            ) : (
              <TriangleAlertIcon aria-hidden="true" className="size-3.5" />
            )}
            {report.steps.length === 0
              ? strings.publish.preflightUnavailable
              : report.ok
              ? strings.publish.preflightOk
              : strings.publish.preflightFailed}
          </p>

          <p className="flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-muted-foreground">
            <span className="flex items-center gap-1">
              <GitBranchIcon aria-hidden="true" className="size-3" />
              <span className="font-mono">{report.branch ?? "—"}</span>
            </span>
            <span className={report.clean ? "text-success" : "text-warning"}>
              {report.clean
                ? strings.publish.preflightClean
                : strings.publish.preflightDirty}
            </span>
            {report.ahead > 0 ? (
              <span>
                {strings.publish.preflightAhead.replace(
                  "{count}",
                  String(report.ahead),
                )}
              </span>
            ) : null}
            {report.behind > 0 ? (
              <span>
                {strings.publish.preflightBehind.replace(
                  "{count}",
                  String(report.behind),
                )}
              </span>
            ) : null}
          </p>

          <ul className="space-y-1.5">
            {report.steps.map((step) => (
              <li key={step.name} className="space-y-1">
                <div className="flex items-center gap-2 text-[11.5px]">
                  {step.ok ? (
                    <CheckIcon
                      aria-hidden="true"
                      className="size-3.5 shrink-0 text-success"
                    />
                  ) : (
                    <XIcon
                      aria-hidden="true"
                      className="size-3.5 shrink-0 text-destructive"
                    />
                  )}
                  <span className="font-medium">{step.name}</span>
                  <span className="min-w-0 flex-1 truncate font-mono text-[10.5px] text-muted-foreground">
                    {step.command}
                  </span>
                  <span className="shrink-0 font-mono text-[10.5px] text-muted-foreground">
                    {(step.durationMs / 1000).toFixed(1)}s
                  </span>
                </div>
                {!step.ok && step.output ? (
                  <pre className="max-h-32 overflow-auto whitespace-pre-wrap rounded-md border border-border/60 bg-muted/30 p-2 font-mono text-[10.5px] leading-relaxed">
                    {step.output}
                  </pre>
                ) : null}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </section>
  );
}

export function WebEnvAudit({ projectId }: { projectId: string }) {
  const report = useQuery({
    queryKey: ["publish", "env", projectId],
    queryFn: () => api.projectEnvReport(projectId),
    staleTime: 5 * 60_000,
  });
  const compare = useMutation({
    mutationFn: () => api.projectEnvCompare(projectId),
    meta: { silent: true },
  });

  if (report.isLoading || report.isError || !report.data) return null;

  const { files, variables, missing, extra } = report.data;
  const summary =
    files.length === 0
      ? strings.publish.envAuditEmpty
      : `${variables.length} ${strings.publish.envAuditKeys} · ${missing.length} ${strings.publish.envAuditMissingShort}`;

  return (
    <Disclosure
      title={strings.publish.envAuditTitle}
      icon={KeyRoundIcon}
      summary={summary}
      className="bg-card"
    >
      <div className="space-y-3">
        {files.length === 0 ? (
          <p className="text-[12px] text-muted-foreground">
            {strings.publish.envAuditEmpty}
          </p>
        ) : (
          <>
            <p className="text-[11px] text-muted-foreground">
              {strings.publish.envAuditMaskedHint}
            </p>

            {missing.length > 0 ? (
              <div className="rounded-md border border-warning/35 bg-warning/10 px-2.5 py-2">
                <p className="text-[11px] font-medium text-warning">
                  {strings.publish.envAuditMissing}
                </p>
                <p className="mt-0.5 break-words font-mono text-[11px] text-warning">
                  {missing.join(", ")}
                </p>
              </div>
            ) : null}

            <ul className="divide-y divide-border/50 overflow-hidden rounded-md border border-border/60">
              {variables.map((variable) => (
                <li
                  key={variable.key}
                  className="flex items-center gap-2 px-2.5 py-1.5 text-[11px]"
                >
                  <span className="min-w-0 flex-1 truncate font-mono">
                    {variable.key}
                  </span>
                  <span className="shrink-0 font-mono text-muted-foreground">
                    {variable.masked}
                  </span>
                  <span className="w-24 shrink-0 truncate text-right font-mono text-[10px] text-muted-foreground">
                    {variable.source}
                  </span>
                </li>
              ))}
            </ul>

            {extra.length > 0 ? (
              <details className="text-[11px] text-muted-foreground">
                <summary className="flex cursor-pointer items-center gap-1">
                  <ChevronRightIcon aria-hidden="true" className="size-3" />
                  {strings.publish.envAuditExtra} ({extra.length})
                </summary>
                <p className="mt-1 break-words font-mono text-[11px]">
                  {extra.join(", ")}
                </p>
              </details>
            ) : null}
          </>
        )}
        <div className="space-y-2 border-t border-border/60 pt-3">
          <Button variant="outline" size="sm" disabled={compare.isPending} onClick={() => compare.mutate()}>
            {compare.isPending ? strings.publish.envCompareRunning : strings.publish.envCompare}
          </Button>
          {compare.isError && <p className="text-[11px] text-warning">{toAppError(compare.error).message}</p>}
          {compare.data?.length === 0 && (
            <p className="text-[11px] text-muted-foreground">{strings.publish.envCompareEmpty}</p>
          )}
          {compare.data?.map(({ provider, onlyLocal, onlyRemote, error }) => (
            <div key={provider} className="space-y-1 text-[11px]">
              <p className="font-medium">{providerLabels[provider]}</p>
              {error ? (
                <p className="text-warning">{error}</p>
              ) : onlyLocal.length === 0 && onlyRemote.length === 0 ? (
                <p className="text-success">{strings.publish.envCompareMatch}</p>
              ) : (
                <ul className="space-y-1 break-words text-muted-foreground">
                  {onlyLocal.length > 0 && (
                    <li>{strings.publish.envCompareMissing} <span className="font-mono">{onlyLocal.join(", ")}</span></li>
                  )}
                  {onlyRemote.length > 0 && (
                    <li>{strings.publish.envCompareRemote} <span className="font-mono">{onlyRemote.join(", ")}</span></li>
                  )}
                </ul>
              )}
            </div>
          ))}
        </div>
      </div>
    </Disclosure>
  );
}
