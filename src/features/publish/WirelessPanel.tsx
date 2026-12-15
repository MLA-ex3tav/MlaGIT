import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  CircleCheckIcon,
  CopyIcon,
  PlayIcon,
  RefreshCwIcon,
  SmartphoneIcon,
  SquareIcon,
  TerminalIcon,
  UnplugIcon,
  WifiIcon,
} from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, toAppError } from "@/lib/api";
import type { Project } from "@/lib/bindings";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

const labels = strings.wireless;

export function WirelessPanel({
  project,
  mode,
}: {
  project: Project;
  /** "web" para proyectos web, "mobile" para apps móviles. */
  mode: "web" | "mobile" | null;
}) {
  const queryClient = useQueryClient();
  const [open, setOpen] = useState(false);
  const [pairAddress, setPairAddress] = useState("");
  const [pairCode, setPairCode] = useState("");
  const [connectAddress, setConnectAddress] = useState("");
  const [selectedSerial, setSelectedSerial] = useState<string | null>(null);
  const queryKey = ["wireless", project.id] as const;

  const status = useQuery({
    queryKey,
    queryFn: () => api.wirelessStatus(project.id),
    enabled: open,
    staleTime: 0,
    refetchInterval: (query) => (query.state.data?.session.running ? 2_500 : 4_000),
    meta: { silent: true },
  });
  const data = status.data;

  useEffect(() => {
    if (!open || !data) return;
    if (!pairAddress && data.pairingServices.length > 0) {
      const first = data.pairingServices[0];
      setPairAddress(`${first.address}:${first.port}`);
    }
    if (!connectAddress && data.connectServices.length > 0) {
      const first = data.connectServices[0];
      setConnectAddress(`${first.address}:${first.port}`);
    }
  }, [open, data, pairAddress, connectAddress]);

  const applyStatus = (next: Awaited<ReturnType<typeof api.wirelessStatus>>) => {
    queryClient.setQueryData(queryKey, next);
  };

  const pair = useMutation({
    mutationFn: () => api.wirelessPair(project.id, pairAddress.trim(), pairCode.trim()),
    meta: { silent: true },
    onSuccess: (next) => {
      applyStatus(next);
      setPairCode("");
      if (next.devices.some((device) => device.state === "device")) {
        toast.success(labels.connected);
      } else {
        toast.info(labels.pairingDone);
      }
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const connect = useMutation({
    mutationFn: () => api.wirelessConnect(project.id, connectAddress.trim()),
    meta: { silent: true },
    onSuccess: (next) => {
      applyStatus(next);
      toast.success(labels.connected);
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const disconnect = useMutation({
    mutationFn: (serial: string) => api.wirelessDisconnect(project.id, serial),
    meta: { silent: true },
    onSuccess: (next) => {
      applyStatus(next);
      toast.success(labels.disconnected);
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const run = useMutation({
    mutationFn: (serial: string) => api.wirelessRun(project.id, serial),
    meta: { silent: true },
    onSuccess: (next) => {
      applyStatus(next);
      if (next.session.running) {
        toast.success(next.session.detail ?? labels.running);
      } else {
        toast.error(labels.runFailed);
      }
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const stop = useMutation({
    mutationFn: () => api.wirelessStop(project.id),
    meta: { silent: true },
    onSuccess: (next) => {
      applyStatus(next);
      toast.success(strings.publish.devStopped);
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  if (!mode) return null;

  const devices = data?.devices ?? [];
  const connected = devices.filter((device) => device.state === "device");
  const activeDevice =
    connected.find((device) => device.serial === selectedSerial) ?? connected[0] ?? null;
  const session = data?.session;
  const running = Boolean(session?.running);
  const busy =
    pair.isPending || connect.isPending || disconnect.isPending || run.isPending || stop.isPending;
  const pairDisabled =
    busy || pair.isPending || pairCode.trim().length !== 6 || !pairAddress.trim();
  const connectDisabled = busy || connect.isPending || !connectAddress.trim();

  async function copyUrl(url: string) {
    try {
      await navigator.clipboard.writeText(url);
      toast.success(labels.copied);
    } catch {
      /* sin portapapeles */
    }
  }

  return (
    <>
      <Button
        size="lg"
        variant="outline"
        className="gap-2"
        onClick={() => setOpen(true)}
        title={labels.title}
      >
        <WifiIcon aria-hidden="true" />
        {labels.button}
      </Button>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="sm:max-w-xl">
          <DialogHeader>
            <DialogTitle className="flex items-center gap-2">
              <WifiIcon aria-hidden="true" className="size-4" />
              {labels.title}
            </DialogTitle>
            <DialogDescription>{labels.subtitle}</DialogDescription>
          </DialogHeader>

          <div className="max-h-[70vh] space-y-4 overflow-y-auto pr-1 text-xs">
            {data && !data.adbAvailable ? (
              <p
                role="alert"
                className="rounded-md border border-destructive/30 bg-destructive/8 px-3 py-2 text-destructive"
              >
                {labels.adbMissing}
              </p>
            ) : null}

            <div className="flex flex-wrap items-center gap-2">
              <Button
                size="sm"
                variant="outline"
                onClick={() => void status.refetch()}
                disabled={status.isFetching}
              >
                <RefreshCwIcon
                  aria-hidden="true"
                  className={status.isFetching ? "motion-safe:animate-spin" : undefined}
                />
                {labels.refresh}
              </Button>
              {data?.lanIp ? (
                <span className="font-mono text-[11px] text-muted-foreground">
                  PC · {data.lanIp}
                </span>
              ) : null}
              {data?.adbPath ? (
                <span
                  className="min-w-0 flex-1 truncate text-right font-mono text-[10.5px] text-muted-foreground"
                  title={data.adbPath}
                >
                  {data.adbPath}
                </span>
              ) : null}
            </div>

            <section className="space-y-2 rounded-lg border border-border bg-card p-3">
              <h3 className="flex items-center gap-1.5 text-[12px] font-medium">
                <SmartphoneIcon aria-hidden="true" className="size-3.5" />
                {labels.devicesTitle}
              </h3>
              {status.isLoading ? (
                <p className="text-muted-foreground">…</p>
              ) : devices.length === 0 ? (
                <div className="space-y-0.5 text-muted-foreground">
                  <p>{labels.noDevices}</p>
                  <p className="text-[11px]">{labels.noDevicesHint}</p>
                </div>
              ) : (
                <ul className="space-y-1.5">
                  {devices.map((device) => {
                    const usable = device.state === "device";
                    const active = activeDevice?.serial === device.serial;
                    return (
                      <li
                        key={device.serial}
                        className={cn(
                          "flex flex-wrap items-center gap-2 rounded-md border px-2.5 py-2",
                          active
                            ? "border-success/40 bg-success/8"
                            : "border-border/70",
                        )}
                      >
                        <div className="min-w-0 flex-1">
                          <p className="flex items-center gap-1.5 font-medium">
                            {device.model ?? device.serial}
                            {active ? (
                              <CircleCheckIcon
                                aria-hidden="true"
                                className="size-3.5 text-success"
                              />
                            ) : null}
                          </p>
                          <p className="truncate font-mono text-[10.5px] text-muted-foreground">
                            {device.serial} · {device.state}
                            {device.wireless ? " · Wi-Fi" : ""}
                          </p>
                        </div>
                        {usable ? (
                          <Button
                            size="xs"
                            variant={active ? "secondary" : "outline"}
                            onClick={() => setSelectedSerial(device.serial)}
                            disabled={busy || active}
                          >
                            {active ? labels.selected : labels.useDevice}
                          </Button>
                        ) : (
                          <span className="text-[11px] text-warning">{device.state}</span>
                        )}
                        {device.wireless ? (
                          <Button
                            size="xs"
                            variant="ghost"
                            onClick={() => disconnect.mutate(device.serial)}
                            disabled={busy}
                          >
                            <UnplugIcon aria-hidden="true" />
                            {labels.disconnect}
                          </Button>
                        ) : null}
                      </li>
                    );
                  })}
                </ul>
              )}
            </section>

            <div className="grid gap-4 sm:grid-cols-2">
              <section className="space-y-2 rounded-lg border border-border bg-card p-3">
                <h3 className="text-[12px] font-medium">{labels.pairingTitle}</h3>
                <p className="text-[11px] leading-relaxed text-muted-foreground">
                  {labels.pairingHint}
                </p>
                {data?.pairingServices.length ? (
                  <div className="flex flex-wrap gap-1.5">
                    {data.pairingServices.map((service) => {
                      const address = `${service.address}:${service.port}`;
                      return (
                        <Button
                          key={`${service.name}-${address}`}
                          size="xs"
                          variant="outline"
                          onClick={() => setPairAddress(address)}
                        >
                          {address}
                        </Button>
                      );
                    })}
                  </div>
                ) : null}
                <div className="space-y-1.5">
                  <Label htmlFor="wireless-pair-address" className="text-[11px]">
                    {labels.pairingAddress}
                  </Label>
                  <Input
                    id="wireless-pair-address"
                    value={pairAddress}
                    onChange={(event) => setPairAddress(event.target.value)}
                    placeholder="192.168.3.50:37123"
                    className="h-8 font-mono text-[11.5px]"
                    autoComplete="off"
                  />
                </div>
                <div className="space-y-1.5">
                  <Label htmlFor="wireless-pair-code" className="text-[11px]">
                    {labels.pairingCode}
                  </Label>
                  <Input
                    id="wireless-pair-code"
                    value={pairCode}
                    onChange={(event) =>
                      setPairCode(event.target.value.replace(/\D/g, "").slice(0, 6))
                    }
                    placeholder="123456"
                    inputMode="numeric"
                    maxLength={6}
                    className="h-8 w-32 font-mono text-[12px] tracking-widest"
                    autoComplete="off"
                  />
                </div>
                <Button
                  size="sm"
                  onClick={() => pair.mutate()}
                  disabled={pairDisabled}
                  title={
                    !pairAddress.trim()
                      ? labels.pairingNeedsAddress
                      : pairCode.trim().length !== 6
                        ? labels.pairingNeedsCode
                        : labels.pair
                  }
                >
                  {pair.isPending ? strings.common.working : labels.pair}
                </Button>
              </section>

              <section className="space-y-2 rounded-lg border border-border bg-card p-3">
                <h3 className="text-[12px] font-medium">{labels.connectingTitle}</h3>
                <p className="text-[11px] leading-relaxed text-muted-foreground">
                  {labels.connectingHint}
                </p>
                {data?.connectServices.length ? (
                  <div className="flex flex-wrap gap-1.5">
                    {data.connectServices.map((service) => {
                      const address = `${service.address}:${service.port}`;
                      return (
                        <Button
                          key={`${service.name}-${address}`}
                          size="xs"
                          variant="outline"
                          onClick={() => setConnectAddress(address)}
                        >
                          {address}
                        </Button>
                      );
                    })}
                  </div>
                ) : null}
                <div className="space-y-1.5">
                  <Label htmlFor="wireless-connect-address" className="text-[11px]">
                    {labels.address}
                  </Label>
                  <Input
                    id="wireless-connect-address"
                    value={connectAddress}
                    onChange={(event) => setConnectAddress(event.target.value)}
                    placeholder="192.168.3.50:41235"
                    className="h-8 font-mono text-[11.5px]"
                    autoComplete="off"
                  />
                </div>
                <Button
                  size="sm"
                  variant="outline"
                  onClick={() => connect.mutate()}
                  disabled={connectDisabled}
                >
                  {connect.isPending ? strings.common.working : labels.connect}
                </Button>
              </section>
            </div>

            <section className="space-y-2.5 rounded-lg border border-border bg-card p-3">
              {running ? (
                <>
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="flex items-center gap-1.5 font-medium text-success">
                      <CircleCheckIcon aria-hidden="true" className="size-3.5" />
                      {labels.running}
                    </span>
                    {session?.device ? (
                      <span className="font-mono text-[10.5px] text-muted-foreground">
                        {session.device}
                      </span>
                    ) : null}
                  </div>
                  {session?.detail ? (
                    <p className="text-[11.5px] leading-relaxed text-muted-foreground">
                      {session.detail}
                    </p>
                  ) : null}
                  {session?.url ? (
                    <div className="flex flex-wrap items-center gap-2">
                      <code className="rounded bg-muted/40 px-1.5 py-0.5 font-mono text-[11px]">
                        {session.url}
                      </code>
                      <Button
                        size="xs"
                        variant="ghost"
                        onClick={() => void copyUrl(session.url as string)}
                      >
                        <CopyIcon aria-hidden="true" />
                      </Button>
                    </div>
                  ) : null}
                  <div className="flex flex-wrap items-center gap-2">
                    <Button
                      size="sm"
                      variant="outline"
                      onClick={() => stop.mutate()}
                      disabled={stop.isPending}
                    >
                      <SquareIcon aria-hidden="true" />
                      {stop.isPending ? strings.common.working : labels.stop}
                    </Button>
                    {session?.logPath ? (
                      <Button
                        size="xs"
                        variant="ghost"
                        onClick={() =>
                          void api
                            .openProjectPath(project.id, session.logPath as string)
                            .catch(() => undefined)
                        }
                      >
                        <TerminalIcon aria-hidden="true" />
                        {labels.log}
                      </Button>
                    ) : null}
                  </div>
                </>
              ) : (
                <>
                  <Button
                    size="sm"
                    onClick={() => {
                      if (activeDevice) run.mutate(activeDevice.serial);
                    }}
                    disabled={busy || run.isPending || !activeDevice}
                  >
                    <PlayIcon aria-hidden="true" />
                    {run.isPending
                      ? strings.common.working
                      : mode === "web"
                        ? labels.runWeb
                        : labels.runApp}
                  </Button>
                  <p className="text-[11px] leading-relaxed text-muted-foreground">
                    {mode === "web" ? labels.webHint : labels.appHint}
                  </p>
                </>
              )}
            </section>
          </div>

          <DialogFooter>
            <Button variant="ghost" onClick={() => setOpen(false)}>
              {strings.common.close}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
