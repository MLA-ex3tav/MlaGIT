import { useEffect, useRef } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  CopyIcon,
  MonitorSmartphoneIcon,
  SmartphoneIcon,
  SquareIcon,
  TerminalIcon,
  WifiIcon,
} from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { api, toAppError } from "@/lib/api";
import { strings } from "@/lib/strings";

import {
  useWirelessStore,
  type ActiveWirelessSession,
} from "./wireless-store";

const labels = strings.wireless;

async function copyUrl(url: string) {
  try {
    await navigator.clipboard.writeText(url);
    toast.success(labels.copied);
  } catch {
    /* sin portapapeles */
  }
}

function ActiveSessionRow({
  entry,
  onOpenProject,
}: {
  entry: ActiveWirelessSession;
  onOpenProject?: (projectId: string) => void;
}) {
  const queryClient = useQueryClient();
  const updateSession = useWirelessStore((state) => state.updateSession);
  const clearSession = useWirelessStore((state) => state.clearSession);
  const requestOpen = useWirelessStore((state) => state.requestOpen);
  const failureShown = useRef(false);
  const queryKey = ["wireless", entry.projectId] as const;

  // Mantiene viva la sesión en segundo plano: detecta si el proceso muere y
  // actualiza la información mostrada en la barra inferior.
  const status = useQuery({
    queryKey,
    queryFn: () => api.wirelessStatus(entry.projectId),
    refetchInterval: (query) =>
      query.state.data?.session.running ? 3_000 : 1_500,
    staleTime: 0,
    meta: { silent: true },
  });

  useEffect(() => {
    const next = status.data?.session;
    if (!next) return;
    if (next.running) {
      failureShown.current = false;
      updateSession(entry.projectId, next);
      return;
    }
    if (next.mode === "failed" && !failureShown.current) {
      failureShown.current = true;
      toast.error(labels.dockFailed, {
        description: next.detail?.slice(0, 300),
      });
    }
    clearSession(entry.projectId);
  }, [status.data, entry.projectId, updateSession, clearSession]);

  const stop = useMutation({
    mutationFn: () => api.wirelessStop(entry.projectId),
    meta: { silent: true },
    onSuccess: (next) => {
      queryClient.setQueryData(queryKey, next);
      clearSession(entry.projectId);
      toast.success(strings.publish.devStopped);
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const { session } = entry;
  const device = session.device;
  const url = session.url;

  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-2 px-3 py-2 sm:px-4">
      <span className="flex size-7 shrink-0 items-center justify-center rounded-md bg-success/10 text-success">
        {entry.mode === "mobile" ? (
          <SmartphoneIcon aria-hidden="true" className="size-3.5" />
        ) : (
          <WifiIcon aria-hidden="true" className="size-3.5" />
        )}
      </span>
      <div className="min-w-0 flex-1">
        <p className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs">
          <span className="flex items-center gap-1.5 font-medium text-success">
            <span className="relative flex size-1.5">
              <span className="absolute inline-flex size-full rounded-full bg-success opacity-60 motion-safe:animate-ping" />
              <span className="relative inline-flex size-1.5 rounded-full bg-success" />
            </span>
            {labels.dockTitle}
          </span>
          <span className="truncate font-medium">{entry.projectName}</span>
          <span className="truncate text-muted-foreground">
            · {labels.dockHint}
          </span>
        </p>
        <p className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 font-mono text-[10.5px] text-muted-foreground">
          {url ? <span className="break-all">{url}</span> : null}
          {device ? <span className="truncate">{device}</span> : null}
          {session.detail ? (
            <span className="truncate font-sans">{session.detail}</span>
          ) : null}
        </p>
      </div>
      <div className="flex shrink-0 items-center gap-1">
        {url ? (
          <Button
            size="xs"
            variant="ghost"
            onClick={() => void copyUrl(url)}
            title={labels.dockCopyUrl}
            aria-label={`${labels.dockCopyUrl} ${entry.projectName}`}
          >
            <CopyIcon aria-hidden="true" />
            <span className="hidden md:inline">{labels.dockCopyUrl}</span>
          </Button>
        ) : null}
        {session.logPath ? (
          <Button
            size="xs"
            variant="ghost"
            onClick={() =>
              void api
                .openProjectPath(entry.projectId, session.logPath as string)
                .catch(() => undefined)
            }
            title={labels.log}
          >
            <TerminalIcon aria-hidden="true" />
            <span className="hidden lg:inline">{labels.log}</span>
          </Button>
        ) : null}
        <Button
          size="xs"
          variant="ghost"
          onClick={() => {
            requestOpen(entry.projectId);
            onOpenProject?.(entry.projectId);
          }}
          title={labels.dockOpen}
        >
          <MonitorSmartphoneIcon aria-hidden="true" />
          {labels.dockOpen}
        </Button>
        <Button
          size="sm"
          variant="outline"
          onClick={() => stop.mutate()}
          disabled={stop.isPending}
        >
          <SquareIcon aria-hidden="true" />
          {stop.isPending ? strings.common.working : labels.stop}
        </Button>
      </div>
    </div>
  );
}

export function WirelessDock({
  onOpenProject,
}: {
  onOpenProject?: (projectId: string) => void;
}) {
  const sessions = useWirelessStore((state) => state.sessions);
  const entries = Object.values(sessions);
  if (entries.length === 0) return null;

  return (
    <section
      aria-label={labels.dockLabel}
      className="shrink-0 divide-y divide-border/70 border-t border-border bg-card/95 backdrop-blur"
    >
      {entries.map((entry) => (
        <ActiveSessionRow
          key={entry.projectId}
          entry={entry}
          onOpenProject={onOpenProject}
        />
      ))}
    </section>
  );
}
