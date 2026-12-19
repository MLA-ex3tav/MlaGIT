import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  CheckCircle2Icon,
  HardDriveIcon,
  RefreshCwIcon,
  SparklesIcon,
  Trash2Icon,
  WrenchIcon,
} from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Disclosure } from "@/components/ui/disclosure";
import { api, toAppError } from "@/lib/api";
import type { CleanupItem } from "@/lib/bindings";
import { cn } from "@/lib/utils";

function formatBytes(bytes?: number | null): string {
  if (!bytes || bytes <= 0) return "";
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  if (bytes < 1024 * 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

const KIND_LABELS: Record<string, string> = {
  cache: "Caché",
  artifacts: "Instaladores",
  builds: "Compilaciones",
  config: "Optimización",
  dependency: "Dependencia",
};

export function CleanupPanel({
  projectId,
  busy = false,
}: {
  projectId: string;
  busy?: boolean;
}) {
  const queryClient = useQueryClient();
  const [opened, setOpened] = useState(false);
  const [runningId, setRunningId] = useState<string | null>(null);
  const queryKey = ["env", projectId, "cleanup"] as const;

  const scan = useQuery({
    queryKey,
    queryFn: () => api.envCleanupScan(projectId),
    enabled: opened,
    staleTime: 60_000,
    meta: { silent: true },
  });

  const clean = useMutation({
    mutationFn: async (itemIds: string[]) => {
      setRunningId(itemIds.length === 1 ? itemIds[0]! : "__all__");
      return api.envCleanupRun(projectId, itemIds);
    },
    meta: { silent: true },
    onSuccess: (result) => {
      queryClient.setQueryData(queryKey, result.report);
      void queryClient.invalidateQueries({ queryKey: ["publish", projectId] });
      void queryClient.invalidateQueries({ queryKey: ["git", projectId] });
      if (result.cleaned.length > 0) {
        const freed = formatBytes(result.freedBytes);
        toast.success(
          freed
            ? `Limpieza completada · ${freed} liberados`
            : `Listo: ${result.cleaned.join(", ")}`,
        );
      }
      if (result.errors.length > 0) {
        toast.error(result.errors.join(" · "));
      }
    },
    onError: (error) => toast.error(toAppError(error).message),
    onSettled: () => setRunningId(null),
  });

  const items = scan.data?.items ?? [];
  const safeItems = items.filter((item) => item.safe);
  const safeBytes = scan.data?.safeReclaimableBytes ?? 0;

  const summary = !opened
    ? "Analizar espacio y cachés"
    : scan.isFetching && !scan.data
      ? "Analizando…"
      : items.length === 0
        ? "Limpio"
        : safeBytes > 0
          ? `${formatBytes(safeBytes)} recuperables`
          : `${items.length} ${items.length === 1 ? "mejora" : "mejoras"}`;

  function runSingle(item: CleanupItem) {
    if (
      !item.safe &&
      !window.confirm(
        `¿Seguro que quieres borrar ${item.path}? Tendrás que volver a instalar las dependencias después.`,
      )
    ) {
      return;
    }
    clean.mutate([item.id]);
  }

  return (
    <Disclosure
      title="Limpieza y espacio"
      icon={HardDriveIcon}
      summary={summary}
      className="mt-3 bg-card"
      onOpenChange={(nextOpen) => {
        if (nextOpen) setOpened(true);
      }}
    >
      <div className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <p className="text-[11.5px] leading-relaxed text-muted-foreground">
            Detecta cachés grandes (Cargo, Next, Vite, Gradle), instaladores sueltos, compilaciones viejas y optimizaciones de proyecto.
          </p>
          <div className="flex flex-wrap items-center gap-2">
            <Button
              size="xs"
              variant="outline"
              onClick={() => void scan.refetch()}
              disabled={scan.isFetching || clean.isPending}
            >
              <RefreshCwIcon
                aria-hidden="true"
                className={cn(scan.isFetching && "animate-spin")}
              />
              Analizar
            </Button>
            {safeItems.length > 0 ? (
              <Button
                size="xs"
                onClick={() => clean.mutate(safeItems.map((i) => i.id))}
                disabled={busy || clean.isPending || scan.isFetching}
              >
                <SparklesIcon aria-hidden="true" />
                {runningId === "__all__"
                  ? "Limpiando…"
                  : safeBytes > 0
                    ? `Limpiar todo lo seguro (${formatBytes(safeBytes)})`
                    : `Aplicar todo (${safeItems.length})`}
              </Button>
            ) : null}
          </div>
        </div>

        {busy ? (
          <p className="text-[11.5px] text-warning">
            Detén la sesión de Testear o la compilación en curso antes de limpiar archivos.
          </p>
        ) : null}

        {scan.isLoading ? (
          <p className="py-2 text-xs text-muted-foreground">
            Escaneando cachés y archivos del proyecto…
          </p>
        ) : scan.isError ? (
          <p role="alert" className="text-xs text-destructive">
            {toAppError(scan.error).message}
          </p>
        ) : items.length === 0 ? (
          <p className="flex items-center gap-1.5 py-1 text-xs text-muted-foreground">
            <CheckCircle2Icon aria-hidden="true" className="size-3.5 text-success" />
            No se encontraron cachés grandes ni optimizaciones pendientes.
          </p>
        ) : (
          <ul className="divide-y divide-border/60 rounded-lg border border-border/70">
            {items.map((item) => {
              const sizeText = formatBytes(item.sizeBytes);
              const isConfig =
                item.kind === "config" || item.kind === "dependency";
              const isItemRunning =
                runningId === item.id || (runningId === "__all__" && item.safe);
              return (
                <li
                  key={item.id}
                  className="flex flex-wrap items-center gap-2.5 px-3 py-2.5"
                >
                  <div className="min-w-48 flex-1 space-y-0.5">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-[12.5px] font-medium text-foreground">
                        {item.title}
                      </span>
                      <span className="text-[10.5px] text-muted-foreground">
                        {KIND_LABELS[item.kind] ?? item.kind}
                      </span>
                      {sizeText ? (
                        <span className="font-mono text-[11px] font-medium tabular-nums text-warning">
                          {sizeText}
                        </span>
                      ) : null}
                      {item.fileCount > 1 ? (
                        <span className="font-mono text-[10.5px] tabular-nums text-muted-foreground">
                          · {item.fileCount.toLocaleString()} archivos
                        </span>
                      ) : null}
                    </div>
                    <p className="text-[11px] leading-relaxed text-muted-foreground">
                      {item.description}
                    </p>
                  </div>
                  <Button
                    size="xs"
                    variant={item.safe ? "outline" : "ghost"}
                    className={cn(
                      !item.safe && "text-destructive hover:text-destructive",
                    )}
                    disabled={busy || clean.isPending}
                    onClick={() => runSingle(item)}
                  >
                    {isConfig ? (
                      <WrenchIcon aria-hidden="true" />
                    ) : (
                      <Trash2Icon aria-hidden="true" />
                    )}
                    {isItemRunning ? "Trabajando…" : item.actionLabel}
                  </Button>
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </Disclosure>
  );
}
