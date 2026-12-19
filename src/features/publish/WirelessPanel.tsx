import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  CircleCheckIcon,
  CopyIcon,
  PlayIcon,
  QrCodeIcon,
  RefreshCwIcon,
  SmartphoneIcon,
  SquareIcon,
  TerminalIcon,
  UnplugIcon,
  WifiIcon,
} from "lucide-react";
import { toast } from "sonner";

import { QrCode } from "@/components/qr-code";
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
import type { Project, WirelessQrPairing } from "@/lib/bindings";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { useWirelessStore } from "./wireless-store";

const labels = strings.wireless;

function suggestedAddress(services: { address: string; port: number }[] = []) {
  const service = services.find((s) => !s.address.includes(":")) ?? services[0];
  return service ? `${service.address}:${service.port}` : "";
}

export function WirelessPanel({
  project,
  mode,
  allowPreview = true,
}: {
  project: Project;
  /** "web" para proyectos web, "mobile" para apps móviles. */
  allowPreview?: boolean;
  mode: "web" | "mobile" | null;
}) {
  const queryClient = useQueryClient();
  const [open, setOpen] = useState(false);
  const [pairMode, setPairMode] = useState<"code" | "qr">("code");
  const [qrPairing, setQrPairing] = useState<WirelessQrPairing | null>(null);
  const [qrError, setQrError] = useState<string | null>(null);
  const [qrSlowHint, setQrSlowHint] = useState(false);
  const [connectionNote, setConnectionNote] = useState<string | null>(null);
  const [manualPair, setPairAddress] = useState<string | null>(null);
  const [pairCode, setPairCode] = useState("");
  const [manualConnect, setConnectAddress] = useState<string | null>(null);
  const pendingKey = `mlagit.wireless.pendingHost.${project.id}`;
  const [pendingHost, setPendingHost] = useState<string | null>(() => {
    try {
      return localStorage.getItem(pendingKey);
    } catch {
      return null;
    }
  });
  const [addingDevice, setAddingDevice] = useState(false);
  useEffect(() => {
    // El código es de un solo uso. Solo se guarda la IP del vínculo pendiente.
    try {
      if (pendingHost) localStorage.setItem(pendingKey, pendingHost);
      else localStorage.removeItem(pendingKey);
    } catch {
      // Si no hay almacenamiento, el vínculo se conserva en memoria.
    }
  }, [pendingKey, pendingHost]);
  const [lastAttempt, setLastAttempt] = useState("");
  const [selectedSerial, setSelectedSerial] = useState<string | null>(null);
  const queryKey = ["wireless", project.id] as const;
  const setActiveSession = useWirelessStore((state) => state.setSession);
  const clearActiveSession = useWirelessStore((state) => state.clearSession);
  const openRequest = useWirelessStore((state) => state.openRequest);
  const consumeOpen = useWirelessStore((state) => state.consumeOpen);

  // La barra inferior puede pedir que se abra este panel para ver el QR, el log, etc.
  useEffect(() => {
    if (openRequest !== project.id) return;
    setOpen(true);
    consumeOpen(project.id);
  }, [openRequest, project.id, consumeOpen]);

  const status = useQuery({
    queryKey,
    queryFn: () => api.wirelessStatus(project.id),
    enabled: open,
    staleTime: 0,
    refetchInterval: (query) => (query.state.data?.session.running ? 2_500 : 4_000),
    meta: { silent: true },
  });
  const data = status.data;
  const [launchFailure, setLaunchFailure] = useState<string | null>(null);
  useEffect(() => {
    if (data?.session.mode === "failed") {
      setLaunchFailure(data.session.detail || labels.runFailed);
    } else if (data?.session.running) {
      setLaunchFailure(null);
    }
  }, [data?.session]);

  // Registra la sesión activa para que siga visible y controlable en la barra
  // inferior incluso si se cierra este diálogo o se cambia de proyecto.
  useEffect(() => {
    if (!data || !mode) return;
    if (data.session.running) {
      setActiveSession(project.id, project.name, mode, data.session);
    } else {
      clearActiveSession(project.id);
    }
  }, [data?.session, mode, project.id, project.name, setActiveSession, clearActiveSession]);

  const pairAddress = manualPair ?? suggestedAddress(data?.pairingServices);
  const services = data?.connectServices.filter((s) => !pendingHost || s.address === pendingHost);
  const discovered = suggestedAddress(services);
  const connectAddress = manualConnect ?? discovered;
  const target = pendingHost && /^\d+$/.test(connectAddress.trim())
    ? `${pendingHost}:${connectAddress.trim()}` : connectAddress.trim();

  useEffect(() => {
    if (data?.devices.some((d) => d.wireless && d.state === "device" &&
      (!pendingHost || d.serial.startsWith(`${pendingHost}:`) ||
        services?.some((s) => d.serial.startsWith(`${s.name}._adb-tls-connect._tcp`))))) {
      setConnectionNote(null);
      setPendingHost(null);
    }
  }, [data?.devices, pendingHost, discovered]);

  const applyStatus = (next: Awaited<ReturnType<typeof api.wirelessStatus>>) => {
    void queryClient.cancelQueries({ queryKey });
    queryClient.setQueryData(queryKey, next);
  };

  const qrStart = useMutation({
    mutationFn: () => api.wirelessQrStart(),
    meta: { silent: true },
    onSuccess: (next) => {
      setQrPairing(next);
      setQrError(null);
      setQrSlowHint(false);
    },
    onError: (error) => {
      setQrPairing(null);
      setQrError(toAppError(error).message);
    },
  });

  const cancelQrPairing = () => {
    setQrPairing(null);
    setQrError(null);
    setQrSlowHint(false);
    void api.wirelessQrCancel().catch(() => undefined);
  };

  const handleOpenChange = (nextOpen: boolean) => {
    setOpen(nextOpen);
    if (!nextOpen) {
      if (!pair.isPending) {
        setPairAddress(null);
        setPairCode("");
      }
      setAddingDevice(false);
      if (!run.isPending) run.reset();
    }
    if (!nextOpen && (pairMode === "qr" || qrPairing)) {
      setPairMode("code");
      cancelQrPairing();
    }
  };

  const qrServiceName = qrPairing?.serviceName ?? null;

  useEffect(() => {
    if (!open || pairMode !== "qr" || !qrServiceName) return;
    let active = true;
    let timer: number | undefined;
    const hintTimer = window.setTimeout(() => {
      if (active) setQrSlowHint(true);
    }, 15_000);

    const scheduleNext = () => {
      if (!active) return;
      timer = window.setTimeout(async () => {
        try {
          const poll = await api.wirelessQrPoll(project.id);
          if (!active) return;
          if (poll.state === "paired") {
            setQrPairing(null);
            setQrSlowHint(false);
            setPairMode("code");
            setAddingDevice(false);
            setPairCode("");
            setPairAddress(null);
            setConnectAddress(null);
            if (poll.status) {
              applyStatus(poll.status);
              setConnectionNote(poll.error ?? null);
              setPendingHost(poll.status.pendingHost ?? null);
              setLastAttempt("");
              if (poll.status.pendingHost) {
                toast.info(labels.pairingDone);
              } else if (poll.error) {
                toast.info(poll.error);
              } else if (poll.status.devices.some((device) => device.state === "device")) {
                toast.success(labels.connected);
              } else {
                toast.info(labels.pairingDone);
              }
            } else {
              toast.info(labels.pairingDone);
            }
            return;
          }
          if (poll.state === "expired") {
            setQrPairing(null);
            setQrSlowHint(false);
            setQrError(poll.error ?? labels.qrExpired);
            return;
          }
        } catch (error) {
          if (active) setQrError(toAppError(error).message);
        }
        scheduleNext();
      }, 1_500);
    };

    scheduleNext();
    return () => {
      active = false;
      if (timer !== undefined) window.clearTimeout(timer);
      window.clearTimeout(hintTimer);
    };
  }, [open, pairMode, qrServiceName, project.id]);

  const pair = useMutation({
    mutationFn: (address: string) => api.wirelessPair(project.id, address, pairCode.trim()),
    meta: { silent: true },
    onMutate: (address) => {
      setPairAddress(address);
      setConnectionNote(null);
    },
    onSuccess: (next) => {
      applyStatus(next);
      setAddingDevice(false);
      setPairCode("");
      setPairAddress(null);
      setConnectAddress(null);
      setPendingHost(next.pendingHost ?? null);
      setLastAttempt("");
      if (next.pendingHost) {
        toast.info(labels.pairingDone);
        return;
      }
      setConnectionNote(next.devices.some((d) => d.state === "device") ? null : labels.pairingDone);
      if (next.devices.some((device) => device.state === "device")) {
        toast.success(labels.connected);
      } else {
        toast.info(labels.pairingDone);
      }
    },
    onError: (error) => {
      setConnectionNote(toAppError(error).message);
      void status.refetch();
    },
  });

  const connect = useMutation({
    mutationFn: (address: string) => api.wirelessConnect(project.id, address),
    meta: { silent: true },
    onSuccess: (next) => {
      applyStatus(next);
      setAddingDevice(false);
      setPendingHost(null);
      setConnectAddress(null);
      setConnectionNote(null);
      toast.success(labels.connected);
    },
    onError: (error, address) => {
      const failure = toAppError(error);
      setConnectionNote(pendingHost
        ? `No se pudo conectar a ${address}. Comprueba el puerto actual. ${failure.details ?? ""}`
        : failure.message);
      void status.refetch();
    },
  });

  useEffect(() => {
    if (!open || !pendingHost || !discovered || manualConnect !== null ||
        discovered === lastAttempt || connect.isPending || pair.isPending ||
        pairCode || pairMode === "qr") return;
    setLastAttempt(discovered);
    connect.mutate(discovered);
  }, [open, pendingHost, discovered, manualConnect, lastAttempt, connect.isPending,
      pair.isPending, pairCode, pairMode]);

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
    mutationFn: (serial: string | null) => api.wirelessRun(project.id, serial),
    onMutate: () => setLaunchFailure(null),
    meta: { silent: true },
    onSuccess: (next) => {
      applyStatus(next);
      if (next.session.running) {
        if (next.session.mode === "capacitor") toast.info(next.session.detail);
        else toast.success(next.session.detail ?? labels.running);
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
  const showConnected = !addingDevice && !pendingHost && connected.some((d) => d.wireless);
  const activeDevice =
    connected.find((device) => device.serial === selectedSerial) ?? connected[0] ?? null;
  const session = data?.session;
  const running = Boolean(session?.running);
  const previewing = running && session?.mode === "web-qr";
  const busy =
    pair.isPending || connect.isPending || disconnect.isPending || run.isPending || stop.isPending;
  const pairingNow = pairMode === "qr" || pairCode.length > 0;
  const wrongPairPort = data?.connectServices.some(
    (s) => pairAddress.trim() === `${s.address}:${s.port}`,
  );
  const wrongConnectPort = data?.pairingServices.some(
    (s) => target === `${s.address}:${s.port}`,
  );
  const pairDisabled = busy || wrongPairPort || pairCode.length !== 6 || !pairAddress.trim();
  const connectDisabled = busy || pairingNow || wrongConnectPort || !connectAddress.trim();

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

      <Dialog open={open} onOpenChange={handleOpenChange}>
        <DialogContent className="sm:max-w-xl">
          <DialogHeader>
            <DialogTitle className="flex items-center gap-2">
              <WifiIcon aria-hidden="true" className="size-4" />
              {labels.title}
            </DialogTitle>
            <DialogDescription>{labels.subtitle}</DialogDescription>
          </DialogHeader>

          <div className="max-h-[70vh] space-y-4 overflow-y-auto pr-1 text-xs">
            {allowPreview && !running ? (
              <section className="flex flex-wrap items-center gap-3 rounded-lg border border-border bg-card p-3">
                <div className="min-w-40 flex-1 space-y-1">
                  <h3 className="font-medium">{labels.previewTitle}</h3>
                  <p className="text-[11px] leading-relaxed text-muted-foreground">{labels.qrWebHint}</p>
                </div>
                <Button
                  size="sm"
                  variant="outline"
                  onClick={() => {
                    if (pairMode === "qr") {
                      setPairMode("code");
                      cancelQrPairing();
                    }
                    run.mutate(null);
                  }}
                  disabled={busy || qrStart.isPending}
                >
                  <QrCodeIcon aria-hidden="true" />
                  {run.isPending && run.variables === null ? strings.common.working : labels.runWebQr}
                </Button>
              </section>
            ) : null}
            {launchFailure && !run.isPending ? (
              <div role="alert" className="space-y-1 text-destructive">
                <p>No se pudo iniciar Live View.</p>
                <pre className="max-h-36 overflow-auto whitespace-pre-wrap break-all text-[11px]">{launchFailure}</pre>
              </div>
            ) : null}
            {run.isError ? (
              <div role="alert" className="space-y-1 text-destructive">
                <p>{toAppError(run.error).message}</p>
                <pre className="max-h-32 overflow-auto whitespace-pre-wrap break-all text-[11px]">{toAppError(run.error).details}</pre>
              </div>
            ) : null}
            <div hidden={previewing} className="space-y-3">
              <h3 className="font-medium">{labels.androidTitle}</h3>
              {connectionNote ? <p role="status" className="text-warning">{connectionNote}</p> : null}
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
                  {labels.devicesTitle} · {connected.length}
                </h3>
                {status.isLoading ? (
                  <p className="text-muted-foreground">…</p>
                ) : devices.length === 0 ? (
                  <div className="space-y-0.5 text-muted-foreground">
                    <p>{labels.noDevices}</p>
                    {!pendingHost && <p className="text-[11px]">{labels.noDevicesHint}</p>}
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
                            <span className="text-[11px] text-warning">
                              {device.state === "offline" ? "Sin conexión" : device.state}
                            </span>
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

              {showConnected || pendingHost ? (
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="flex items-center gap-1.5 text-success">
                    <CircleCheckIcon aria-hidden="true" className="size-3.5" />
                    {pendingHost ? "Vinculación completada. Falta conectar." : "Móvil conectado"}
                  </span>
                  <Button size="xs" variant="ghost" disabled={busy} onClick={() => {
                    setAddingDevice(true);
                    setPendingHost(null);
                    setConnectionNote(null);
                    setConnectAddress(null);
                    setPairAddress(null);
                    setPairCode("");
                  }}>
                    Vincular otro móvil
                  </Button>
                </div>
              ) : null}
              {!showConnected && (
              <div className={cn("grid gap-4", !pendingHost && "sm:grid-cols-2")}>
                {!pendingHost && (
                <section className="space-y-2 rounded-lg border border-border bg-card p-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <h3 className="text-[12px] font-medium">{labels.pairingTitle}</h3>
                    <div className="flex items-center gap-1" role="group" aria-label={labels.pairingTitle}>
                      <Button
                        size="xs"
                        variant={pairMode === "code" ? "secondary" : "ghost"}
                        aria-pressed={pairMode === "code"}
                        disabled={pair.isPending}
                        onClick={() => {
                          setPairMode("code");
                          cancelQrPairing();
                        }}
                      >
                        {labels.pairingTabCode}
                      </Button>
                      <Button
                        size="xs"
                        variant={pairMode === "qr" ? "secondary" : "ghost"}
                        aria-pressed={pairMode === "qr"}
                        disabled={pair.isPending}
                        onClick={() => {
                          setPairMode("qr");
                          setQrError(null);
                          setQrSlowHint(false);
                          if (!qrPairing && !qrStart.isPending) {
                            qrStart.mutate();
                          }
                        }}
                      >
                        <QrCodeIcon aria-hidden="true" className="size-3" />
                        {labels.pairingTabQr}
                      </Button>
                    </div>
                  </div>

                  {pairMode === "qr" ? (
                    <div className="space-y-2.5">
                      <p className="text-[11px] leading-relaxed text-muted-foreground">
                        {labels.qrPairHint}
                      </p>
                      {qrError ? (
                        <p role="alert" className="text-[11px] text-destructive">
                          {qrError}
                        </p>
                      ) : null}
                      {qrPairing ? (
                        <div className="flex flex-col items-center gap-2 py-1">
                          <QrCode
                            value={qrPairing.qrPayload}
                            size={180}
                            label={labels.qrPairAlt}
                          />
                          <p className="text-[11px] text-muted-foreground">
                            {labels.qrWaiting}
                          </p>
                          {qrSlowHint ? (
                            <p className="text-center text-[10.5px] leading-relaxed text-warning">
                              {labels.qrMdnsHint}
                            </p>
                          ) : null}
                        </div>
                      ) : qrStart.isPending ? (
                        <p className="py-6 text-center text-[11px] text-muted-foreground">
                          {strings.common.working}
                        </p>
                      ) : null}
                      <Button
                        size="xs"
                        variant="outline"
                        onClick={() => {
                          setQrError(null);
                          qrStart.mutate();
                        }}
                        disabled={qrStart.isPending}
                      >
                        <RefreshCwIcon aria-hidden="true" />
                        {labels.qrRefresh}
                      </Button>
                    </div>
                  ) : (
                    <>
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
                                disabled={pair.isPending}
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
                          readOnly={pair.isPending}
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
                          readOnly={pair.isPending}
                          onChange={(event) => {
                            const code = event.target.value.replace(/\D/g, "").slice(0, 6);
                            if (code && pairAddress) setPairAddress(pairAddress);
                            setPairCode(code);
                          }}
                          placeholder="123456"
                          inputMode="numeric"
                          maxLength={6}
                          className="h-8 w-32 font-mono text-[12px] tracking-widest"
                          autoComplete="off"
                        />
                      </div>
                      {wrongPairPort || (pairCode && !pairAddress.trim()) ? (
                        <p role="status" className="text-[11px] text-warning">
                          {wrongPairPort ? "Ese puerto es de conexión. " : ""}
                          Copia aquí la IP y el puerto que aparecen junto al código de seis dígitos.
                        </p>
                      ) : null}
                      <Button
                        size="sm"
                        onClick={() => pair.mutate(pairAddress.trim())}
                        disabled={pairDisabled}
                        title={
                          !pairAddress.trim()
                            ? labels.pairingNeedsAddress
                            : pairCode.trim().length !== 6
                              ? labels.pairingNeedsCode
                              : labels.pair
                        }
                      >
                        {pair.isPending ? "Vinculando y buscando conexión…" : labels.pair}
                      </Button>
                    </>
                  )}
                </section>
                )}

                <section className="space-y-2 rounded-lg border border-border bg-card p-3">
                  <h3 className="text-[12px] font-medium">
                    {pendingHost ? `Vinculado · ${pendingHost}` : labels.connectingTitle}
                  </h3>
                  <p className="text-[11px] leading-relaxed text-muted-foreground">
                    {pairingNow || wrongConnectPort
                      ? "Primero completa el emparejamiento. MlaGIT intentará conectarse automáticamente."
                      : pendingHost
                        ? "En la pantalla principal de Depuración inalámbrica, busca IP y puerto. Escribe solo los números después de los dos puntos."
                        : labels.connectingHint}
                  </p>
                  {services?.length ? (
                    <div className="flex flex-wrap gap-1.5">
                      {services.map((service) => {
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
                      {pendingHost ? "Puerto de conexión" : labels.address}
                    </Label>
                    <Input
                      id="wireless-connect-address"
                      value={connectAddress}
                      readOnly={connect.isPending}
                      onChange={(event) => setConnectAddress(event.target.value)}
                      placeholder={pendingHost ? "Ej. 41235" : "192.168.3.50:41235"}
                      className="h-8 font-mono text-[11.5px]"
                      autoComplete="off"
                    />
                  </div>
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => connect.mutate(target)}
                    disabled={connectDisabled}
                  >
                    {connect.isPending ? strings.common.working : labels.connect}
                  </Button>
                </section>
              </div>
              )}

            </div>
            <section className="space-y-2.5 rounded-lg border border-border bg-card p-3">
              {running ? (
                <>
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="flex items-center gap-1.5 font-medium text-success">
                      <CircleCheckIcon aria-hidden="true" className="size-3.5" />
                      {previewing ? labels.previewTitle : labels.running}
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
                  <p className="text-[11px] leading-relaxed text-muted-foreground">
                    {labels.backgroundHint}
                  </p>
                  {session?.url ? (
                    <div className="flex flex-wrap items-center gap-3">
                      {previewing && session.lanUrl ? (
                        <QrCode
                          value={session.lanUrl}
                          size={180}
                          label={labels.qrWebAlt}
                        />
                      ) : null}
                      <div className="min-w-0 flex-1 space-y-1.5">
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
                        {session.lanUrl && session.lanUrl !== session.url ? (
                          <div className="flex flex-wrap items-center gap-2">
                            <code className="rounded bg-muted/40 px-1.5 py-0.5 font-mono text-[11px] text-muted-foreground">
                              {session.lanUrl}
                            </code>
                            <Button
                              size="xs"
                              variant="ghost"
                              onClick={() => void copyUrl(session.lanUrl as string)}
                            >
                              <CopyIcon aria-hidden="true" />
                            </Button>
                          </div>
                        ) : null}
                        {previewing ? (
                          <p className="text-[11px] text-muted-foreground">
                            {labels.qrWebHint}
                          </p>
                        ) : null}
                      </div>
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
                  <div className="flex flex-wrap items-center gap-2">
                    <Button
                      size="sm"
                      onClick={() => {
                        if (activeDevice) run.mutate(activeDevice.serial);
                      }}
                      disabled={busy || run.isPending || !activeDevice}
                    >
                      <PlayIcon aria-hidden="true" />
                      {run.isPending && run.variables !== null
                        ? strings.common.working
                        : mode === "web"
                          ? labels.runWeb
                          : labels.runApp}
                    </Button>
                  </div>
                  <p className="text-[11px] leading-relaxed text-muted-foreground">
                    {mode === "web" ? labels.webHint : labels.appHint}
                  </p>
                </>
              )}
            </section>
          </div>

          <DialogFooter>
            <Button variant="ghost" onClick={() => handleOpenChange(false)}>
              {strings.common.close}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
