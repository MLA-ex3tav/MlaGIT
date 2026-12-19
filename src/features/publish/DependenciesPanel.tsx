import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  ArrowUpCircleIcon,
  PackageIcon,
  RefreshCwIcon,
} from "lucide-react";

import { ErrorState, LoadingState } from "@/components/state";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Disclosure } from "@/components/ui/disclosure";
import { Input } from "@/components/ui/input";
import { api } from "@/lib/api";
import type { ProjectDependency } from "@/lib/bindings";
import { strings } from "@/lib/strings";

import { useDependencyJobsStore } from "./dependency-jobs-store";

const labels = strings.dependencies;

type Update = { name: string; version: string; changeRange: boolean };

function hasUpdate(entry: ProjectDependency) {
  return Boolean(entry.compatible || entry.latest);
}

function majorOf(version?: string | null) {
  if (!version) return null;
  const match = /(\d+)/.exec(version);
  return match ? Number(match[1]) : null;
}

/// A major jump (latest outside the declared range) is the most urgent kind
/// of update: it may include breaking changes.
function isCritical(entry: ProjectDependency) {
  const latest = majorOf(entry.latest);
  const current = majorOf(entry.current ?? entry.declared);
  return latest !== null && current !== null && latest > current;
}

function urgency(entry: ProjectDependency) {
  if (isCritical(entry)) return 0;
  if (entry.compatible) return 1;
  if (entry.latest) return 2;
  return 3;
}

export function DependenciesPanel({
  projectId,
  projectName,
  busy,
}: {
  projectId: string;
  projectName: string;
  busy: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [outdatedOnly, setOutdatedOnly] = useState(false);
  const [target, setTarget] = useState<Update | null>(null);
  const [confirmAll, setConfirmAll] = useState(false);
  const client = useQueryClient();
  const job = useDependencyJobsStore((state) => state.jobs[projectId]);
  const running = job?.status === "running";
  const queryKey = ["dependencies", projectId] as const;
  const report = useQuery({
    queryKey,
    queryFn: () => api.projectDependencies(projectId),
    enabled: open,
    staleTime: 5 * 60_000,
    retry: false,
    meta: { silent: true },
  });

  const entries = report.data?.entries ?? [];
  const needle = search.trim().toLowerCase();
  const filtered = entries.filter(
    (entry) =>
      (!outdatedOnly || hasUpdate(entry)) &&
      `${entry.name} ${entry.manifest} ${entry.group}`
        .toLowerCase()
        .includes(needle),
  );
  const updateCount = entries.filter(hasUpdate).length;
  const criticalCount = entries.filter(isCritical).length;
  const sorted = [...filtered].sort(
    (a, b) => urgency(a) - urgency(b) || a.name.localeCompare(b.name),
  );
  const planned = entries
    .filter(
      (entry) =>
        entry.manifest === "package.json" &&
        entry.updateSupported &&
        Boolean(entry.compatible),
    )
    .map((entry) => ({
      name: entry.name,
      version: entry.compatible as string,
    }));
  const updatableCount = planned.length;
  const disabled = running || report.isFetching || busy;

  function choose(next: Update) {
    setTarget(next);
  }

  function chooseAll() {
    setConfirmAll(true);
  }

  function startSingle() {
    if (!target) return;
    const next = target;
    setTarget(null);
    void useDependencyJobsStore.getState().runUpdate({
      projectId,
      projectName,
      queryClient: client,
      name: next.name,
      version: next.version,
      changeRange: next.changeRange,
    });
  }

  function startAll() {
    const items = planned;
    setConfirmAll(false);
    if (items.length === 0) return;
    void useDependencyJobsStore.getState().runUpdateAll({
      projectId,
      projectName,
      queryClient: client,
      planned: items,
    });
  }

  return (
    <>
      <Disclosure
        title={labels.title}
        icon={PackageIcon}
        summary={
          report.data &&
          `${entries.length} paquetes${updateCount ? ` · ${updateCount} por actualizar` : ""}${criticalCount ? ` · ${criticalCount} ${labels.criticalSummary}` : ""}`
        }
        onOpenChange={setOpen}
        className="bg-card"
      >
        <div className="space-y-3">
          <div className="flex flex-wrap items-center gap-2">
            <Input
              aria-label={labels.filter}
              placeholder={labels.filter}
              type="search"
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              className="h-8 w-52"
            />
            <label className="flex items-center gap-1.5 text-xs text-muted-foreground">
              <input
                type="checkbox"
                checked={outdatedOnly}
                onChange={(event) => setOutdatedOnly(event.target.checked)}
              />
              {labels.onlyUpdates}
            </label>
            <div className="ml-auto flex flex-wrap items-center gap-2">
              {updatableCount > 0 ? (
                <Button
                  size="sm"
                  disabled={disabled}
                  onClick={chooseAll}
                  aria-label={`${labels.updateAll} (${updatableCount})`}
                >
                  <ArrowUpCircleIcon aria-hidden="true" />
                  {labels.updateAll} ({updatableCount})
                </Button>
              ) : null}
              <Button
                variant="outline"
                size="sm"
                disabled={report.isFetching || disabled}
                onClick={() => void report.refetch()}
              >
                <RefreshCwIcon
                  aria-hidden="true"
                  className={
                    report.isFetching ? "motion-safe:animate-spin" : undefined
                  }
                />
                {labels.refresh}
              </Button>
            </div>
          </div>

          {report.isLoading ? <LoadingState /> : null}
          {report.isError ? (
            <ErrorState
              error={report.error}
              onRetry={() => void report.refetch()}
            />
          ) : null}
          {report.data?.checkError ? (
            <p role="status" className="text-xs text-warning">
              {report.data.checkError}
            </p>
          ) : null}
          {report.data &&
          (!report.data.checked ||
            entries.some((entry) => entry.manifest !== "package.json")) ? (
            <p className="text-xs text-muted-foreground">{labels.inventory}</p>
          ) : null}
          {report.data?.checked && updateCount === 0 ? (
            <p className="text-xs text-muted-foreground">
              {labels.allCurrent}
            </p>
          ) : null}

          {filtered.length > 0 ? (
            <div className="max-h-96 overflow-auto rounded-lg border border-border">
              <table className="w-full text-left text-xs">
                <thead className="sticky top-0 z-10 bg-muted text-muted-foreground [&_th]:font-semibold">
                  <tr>
                    <th className="p-2">Paquete</th>
                    <th className="p-2">{labels.current}</th>
                    <th className="p-2">{labels.compatible}</th>
                    <th className="p-2">{labels.latest}</th>
                    <th className="p-2">
                      <span className="sr-only">{labels.update}</span>
                    </th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-border/60 [&_tr]:transition-colors [&_tr:hover]:bg-accent/40">
                  {sorted.map((entry) => (
                    <tr key={`${entry.manifest}:${entry.group}:${entry.name}`}>
                      <td className="p-2">
                        <span className="font-mono font-medium">
                          {entry.name}
                        </span>
                        {isCritical(entry) ? (
                          <span
                            title={labels.criticalHint}
                            className="ml-2 text-[11px] font-medium text-destructive"
                          >
                            {labels.critical}
                          </span>
                        ) : entry.compatible ? (
                          <span
                            title={labels.compatibleHint}
                            className="ml-2 text-[11px] font-medium text-warning"
                          >
                            {labels.updatable}
                          </span>
                        ) : null}
                        <span
                          className="block text-[10.5px] text-muted-foreground"
                          title={`${entry.group} · ${labels.declared} ${entry.declared}`}
                        >
                          {entry.manifest} · {entry.declared}
                        </span>
                      </td>
                      <td className="p-2 font-mono">{entry.current ?? "—"}</td>
                      <td className="p-2 font-mono text-success">
                        {entry.compatible ?? "—"}
                      </td>
                      <td className="p-2 font-mono text-warning">
                        {entry.latest ?? "—"}
                      </td>
                      <td className="p-2">
                        {entry.updateSupported ? (
                          <div className="flex flex-wrap justify-end gap-1.5">
                            {entry.compatible ? (
                              <Button
                                variant="outline"
                                size="xs"
                                disabled={disabled}
                                aria-label={`${labels.update} ${entry.name}`}
                                onClick={() =>
                                  choose({
                                    name: entry.name,
                                    version: entry.compatible!,
                                    changeRange: false,
                                  })
                                }
                              >
                                {labels.update}
                              </Button>
                            ) : null}
                            {entry.latest &&
                            entry.latest !== entry.compatible ? (
                              <Button
                                variant="ghost"
                                size="xs"
                                disabled={disabled}
                                aria-label={`${labels.changeRange} de ${entry.name}`}
                                onClick={() =>
                                  choose({
                                    name: entry.name,
                                    version: entry.latest!,
                                    changeRange: true,
                                  })
                                }
                              >
                                {labels.changeRange}
                              </Button>
                            ) : null}
                          </div>
                        ) : null}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : report.data ? (
            <p className="text-xs text-muted-foreground">
              {entries.length ? labels.noMatches : labels.missing}
            </p>
          ) : null}
        </div>
      </Disclosure>

      <Dialog
        open={target !== null}
        onOpenChange={(next) => {
          if (!next) setTarget(null);
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              {target &&
                `${labels.update} ${target.name} a ${target.version}`}
            </DialogTitle>
            <DialogDescription>
              {target?.changeRange
                ? labels.confirmRange
                : labels.confirmCompatible}
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setTarget(null)}>
              {strings.common.cancel}
            </Button>
            <Button disabled={disabled || !target} onClick={startSingle}>
              {labels.update}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog
        open={confirmAll}
        onOpenChange={(next) => {
          if (!next) setConfirmAll(false);
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              {labels.confirmUpdateAllTitle.replace(
                "{count}",
                String(updatableCount),
              )}
            </DialogTitle>
            <DialogDescription>
              {labels.confirmUpdateAllBody.replace(
                "{count}",
                String(updatableCount),
              )}
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setConfirmAll(false)}>
              {strings.common.cancel}
            </Button>
            <Button
              disabled={updatableCount === 0}
              onClick={startAll}
            >
              {labels.updateAll}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
