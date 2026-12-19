import { useCallback, useEffect, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Menu } from "@base-ui/react/menu";
import { LogicalPosition, LogicalSize } from "@tauri-apps/api/dpi";
import { Webview, getAllWebviews } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  ArrowRightIcon,
  BugIcon,
  CameraIcon,
  CopyIcon,
  HistoryIcon,
  MenuIcon,
  MonitorIcon,
  SaveIcon,
  RefreshCwIcon,
  SmartphoneIcon,
  SquareIcon,
  Trash2Icon,
  XIcon,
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
import { api, toAppError } from "@/lib/api";
import type { Project } from "@/lib/bindings";
import { notifyOpenError } from "@/lib/notify";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import {
  clampMobilePreviewWidth,
  DEFAULT_MOBILE_PREVIEW_WIDTH,
  MIN_MOBILE_PREVIEW_WIDTH,
  usePreviewStore,
} from "./preview-store";
import { WebCheckpoints } from "./WebCheckpoints";

const modalSelector = '[data-slot="dialog-overlay"]';
const menuSelector = '[data-slot="preview-menu"]';
const menuItemClass =
  "flex cursor-default items-center gap-2 rounded-md px-2.5 py-2 text-[13px] outline-none data-disabled:opacity-50 data-highlighted:bg-accent [&_svg]:size-4";
const MOBILE_PREVIEW_CORNER_RADIUS = 17;

function previewCornerRadiusPx() {
  return Math.round(
    MOBILE_PREVIEW_CORNER_RADIUS * (window.devicePixelRatio || 1),
  );
}

function updateRegion(label: string, radius: number, stage: HTMLElement) {
  const menu = document.querySelector(menuSelector);
  if (!menu) return api.previewRoundCorners(label, radius);
  const bounds = stage.getBoundingClientRect();
  const popup = menu.getBoundingClientRect();
  const scale = window.devicePixelRatio || 1;
  return api.previewRoundCorners(label, radius, [
    Math.floor((popup.left - bounds.left) * scale),
    Math.floor((popup.top - bounds.top) * scale),
    Math.ceil((popup.right - bounds.left) * scale),
    Math.ceil((popup.bottom - bounds.top) * scale),
  ]);
}

/** Valida la dirección escrita en el visor y añade `http://` si falta el esquema. */
export function normalizePreviewAddress(input: string): string | null {
  const trimmed = input.trim();
  if (!trimmed || /\s/.test(trimmed)) return null;
  const candidate = /^[a-zA-Z][a-zA-Z0-9+.-]*:\/\//.test(trimmed)
    ? trimmed
    : `http://${trimmed}`;
  try {
    const parsed = new URL(candidate);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
    if (!parsed.hostname) return null;
    return candidate;
  } catch {
    return null;
  }
}

/**
 * The dev server renders in a child webview of the
 * main window (top-level pages sending X-Frame-Options still work), positioned
 * exactly over the empty stage below the thin control bar.
 */
export function WebPreviewPane({
  project,
  url: initialUrl,
}: {
  project: Project;
  url: string;
}) {
  const close = usePreviewStore((state) => state.close);
  const mode = usePreviewStore((state) => state.mode);
  const setMode = usePreviewStore((state) => state.setMode);
  const storeUrl = usePreviewStore((state) => state.url);
  const setUrl = usePreviewStore((state) => state.setUrl);
  const mobileWidth = usePreviewStore((state) => state.mobileWidth);
  const setMobileWidth = usePreviewStore((state) => state.setMobileWidth);
  const url = storeUrl ?? initialUrl;
  const queryClient = useQueryClient();
  const [reloads, setReloads] = useState(0);
  const [webviewLabel, setWebviewLabel] = useState<string | null>(null);
  const [confirmClear, setConfirmClear] = useState(false);
  const [menuPositioner, setMenuPositioner] = useState<HTMLDivElement | null>(null);
  const [showDiagnostics, setShowDiagnostics] = useState(false);
  const [copyStatus, setCopyStatus] = useState<"copied" | "failed" | null>(null);
  const [draftUrl, setDraftUrl] = useState(url);
  const [urlError, setUrlError] = useState(false);
  const [resizing, setResizing] = useState(false);
  const stageRef = useRef<HTMLDivElement | null>(null);
  const paneRef = useRef<HTMLElement | null>(null);
  const modeRef = useRef(mode);
  modeRef.current = mode;
  const dragRef = useRef<{ startX: number; startWidth: number; max: number } | null>(
    null,
  );

  function stageMaxWidth() {
    // Deja espacio mínimo al proyecto para no tapar toda la app.
    const parentWidth = paneRef.current?.parentElement?.clientWidth ?? 0;
    const available = parentWidth > 0 ? parentWidth : window.innerWidth;
    return Math.max(MIN_MOBILE_PREVIEW_WIDTH, available - 280);
  }

  function beginResize(event: React.PointerEvent<HTMLDivElement>) {
    if (mode !== "mobile") return;
    event.preventDefault();
    try {
      event.currentTarget.setPointerCapture(event.pointerId);
    } catch {
      /* sin captura de puntero */
    }
    const measured = paneRef.current?.getBoundingClientRect().width ?? 0;
    dragRef.current = {
      startX: event.clientX,
      startWidth: measured > 0 ? measured : mobileWidth,
      max: stageMaxWidth(),
    };
    setResizing(true);
  }

  function updateResize(event: React.PointerEvent<HTMLDivElement>) {
    const drag = dragRef.current;
    if (!drag) return;
    const delta = drag.startX - event.clientX;
    setMobileWidth(
      Math.min(drag.max, clampMobilePreviewWidth(drag.startWidth + delta)),
    );
  }

  function endResize(event: React.PointerEvent<HTMLDivElement>) {
    if (!dragRef.current) return;
    dragRef.current = null;
    setResizing(false);
    try {
      event.currentTarget.releasePointerCapture(event.pointerId);
    } catch {
      /* sin captura de puntero */
    }
  }

  useEffect(() => {
    setDraftUrl(url);
    setUrlError(false);
  }, [url]);

  function applyAddress() {
    const next = normalizePreviewAddress(draftUrl);
    if (!next) {
      setUrlError(true);
      toast.error(strings.publish.previewUrlInvalid);
      return;
    }
    setUrlError(false);
    setDraftUrl(next);
    if (next !== url) {
      setUrl(next);
    } else {
      setReloads((count) => count + 1);
    }
  }

  const diagnostics = useQuery({
    queryKey: ["preview", "diagnostics", webviewLabel],
    queryFn: () => api.previewDiagnostics(webviewLabel as string),
    enabled: Boolean(webviewLabel),
    refetchInterval: 5000,
    retry: false,
  });
  const diagnosticErrors = diagnostics.data?.slice().reverse() ?? [];

  async function copyDiagnostics(messages: string[]) {
    try {
      await navigator.clipboard.writeText(messages.join("\n\n"));
      toast.success(messages.length === 1 ? "Error copiado" : "Errores copiados");
    } catch {
      toast.error("No se pudo copiar al portapapeles. Selecciona el texto y pulsa Ctrl+C.");
    }
  }

  const clearDiagnostics = async () => {
    if (!webviewLabel) return;
    await api
      .previewDiagnostics(webviewLabel, true)
      .then((errors) => {
        queryClient.setQueryData(["preview", "diagnostics", webviewLabel], errors);
      })
      .catch(() => toast.error(strings.publish.diagnosticsUnavailable));
  };

  const clearCache = useMutation({
    mutationFn: (label: string) => api.previewClearCache(label),
    onSuccess: () => {
      setConfirmClear(false);
      toast.success("Caché y cookies borradas. Visor recargado.");
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const regionUpdate = useRef<Promise<unknown> | null>(null);
  const capture = useMutation({
    mutationFn: async () => {
      // Esperar al cierre del menú y al repintado de la ventana nativa.
      await new Promise(requestAnimationFrame);
      await regionUpdate.current;
      await new Promise(requestAnimationFrame);
      const rect = stageRef.current?.getBoundingClientRect();
      if (!rect) {
        throw new Error(strings.publish.captureFailed);
      }
      return api.previewCapture(
        project.id,
        rect.x,
        rect.y,
        rect.width,
        rect.height,
      );
    },
    onMutate: () => setCopyStatus(null),
  });
  const screenshot = capture.data;

  async function copyCapture(pngBase64: string) {
    try {
      const bytes = Uint8Array.from(atob(pngBase64), (char) => char.charCodeAt(0));
      const image = new Blob([bytes], { type: "image/png" });
      await navigator.clipboard.write([new ClipboardItem({ "image/png": image })]);
      setCopyStatus("copied");
    } catch {
      setCopyStatus("failed");
    }
  }

  const stop = useMutation({
    mutationFn: () => api.publishDevStop(project.id),
    onSuccess: () => {
      close();
      void queryClient.invalidateQueries({
        queryKey: ["publish", project.id, "dev"],
      });
      toast.success(strings.publish.devStopped);
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  // Cerrar el visor no debe dejar el servidor de desarrollo corriendo en
  // segundo plano (bloqueaba el modo Wi-Fi y el botón Testear/Detener).
  const closeViewer = useCallback(() => {
    close();
    void api
      .publishDevStop(project.id)
      .then(() => {
        queryClient.setQueryData(["publish", project.id, "dev"], {
          running: false,
          pid: null,
          logPath: null,
        });
      })
      .catch(() => undefined);
  }, [close, project.id, queryClient]);

  useEffect(() => {
    const stage = stageRef.current;
    if (!stage) return;

    const label = `web-preview-${project.id}-${Date.now()}-${Math.random()
      .toString(36)
      .slice(2, 7)}`;
    setWebviewLabel(label);
    let webview: Webview | null = null;
    let frame = 0;
    let visible = true;

    // The native layer is above the DOM, including portaled app dialogs.
    const syncVisibility = () => {
      const show = !document.querySelector(modalSelector);
      if (!webview || show === visible) return;
      visible = show;
      void (show ? webview.show() : webview.hide()).catch(() => undefined);
    };

    const sync = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        if (!webview) return;
        const rect = stage.getBoundingClientRect();
        if (rect.width < 2 || rect.height < 2) return;
        const radius =
          modeRef.current === "mobile" ? previewCornerRadiusPx() : 0;
        void Promise.all([
          webview.setPosition(new LogicalPosition(rect.x, rect.y)),
          webview.setSize(new LogicalSize(rect.width, rect.height)),
        ])
          .then(() => {
            if (!webview) return;
            return updateRegion(label, radius, stage);
          })
          .catch(() => undefined);
      });
    };

    // Deferred one tick so StrictMode's discard-and-remount does not create a
    // second native layer on top of the first.
    const createTimer = window.setTimeout(() => {
      const rect = stage.getBoundingClientRect();
      if (rect.width < 2 || rect.height < 2) return;

      const created = new Webview(getCurrentWindow(), label, {
        url,
        x: rect.x,
        y: rect.y,
        width: Math.round(rect.width),
        height: Math.round(rect.height),
      });
      webview = created;
      syncVisibility();

      // A full page reload (e.g. Vite) skips React cleanup, leaving the
      // previous native webview orphaned on top of the app. Drop those.
      if (typeof getAllWebviews === "function") {
        void getAllWebviews()
          .then((views) =>
            Promise.all(
              views
                .filter(
                  (view) =>
                    view.label.startsWith("web-preview-") &&
                    view.label !== label,
                )
                .map((view) => view.close().catch(() => undefined)),
            ),
          )
          .catch(() => undefined);
      }

      sync();
    }, 0);

    const observer =
      typeof ResizeObserver !== "undefined"
        ? new ResizeObserver(sync)
        : null;
    observer?.observe(stage);
    const modalObserver = new MutationObserver(syncVisibility);
    modalObserver.observe(document.body, { childList: true, subtree: true });
    window.addEventListener("resize", sync);

    return () => {
      clearTimeout(createTimer);
      cancelAnimationFrame(frame);
      observer?.disconnect();
      modalObserver.disconnect();
      window.removeEventListener("resize", sync);
      setWebviewLabel((current) => (current === label ? null : current));
      void webview?.close().catch(() => undefined);
    };
  }, [project.id, url, reloads]);

  // Mobile mode swaps the native cursor inside the preview page for a
  // simulated fingertip; the Rust side re-applies it after page loads.
  // También recorta las esquinas redondeadas del webview nativo.
  useEffect(() => {
    if (!webviewLabel) return;
    void api
      .previewTouchCursor(webviewLabel, mode === "mobile")
      .catch(() => undefined);
  }, [webviewLabel, mode]);

  useEffect(() => {
    const stage = stageRef.current;
    if (!webviewLabel || !stage) return;
    const apply = () => {
      const radius = mode === "mobile" ? previewCornerRadiusPx() : 0;
      regionUpdate.current = updateRegion(webviewLabel, radius, stage).catch(() => undefined);
    };
    apply();
    if (!menuPositioner) return;
    // Base UI posiciona el menú después del montaje y lo reajusta al cambiar de tamaño.
    const position = new MutationObserver(apply);
    position.observe(menuPositioner, { attributes: true, attributeFilter: ["style"] });
    const size = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(apply);
    size?.observe(menuPositioner);
    return () => {
      position.disconnect();
      size?.disconnect();
    };
  }, [webviewLabel, mode, menuPositioner]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target?.closest("input, textarea, select, [contenteditable='true']")) {
        return;
      }
      if (
        event.key === "Escape" &&
        !event.defaultPrevented &&
        !document.querySelector(modalSelector) &&
        !document.querySelector(menuSelector)
      ) {
        closeViewer();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [closeViewer]);

  return (
    <section
      ref={paneRef}
      aria-label={strings.publish.openWeb}
      style={
        mode === "mobile"
          ? { width: `min(${mobileWidth}px, 100%)` }
          : undefined
      }
      className={cn(
        "flex h-full min-w-0 shrink-0 flex-col overflow-hidden bg-background",
        mode === "mobile" ? undefined : "w-full",
        resizing
          ? "transition-none"
          : "transition-[width] duration-300 ease-in-out motion-reduce:transition-none",
      )}
    >
      <header className="flex h-12 shrink-0 items-center gap-1.5 border-b border-border bg-card pl-2 pr-2">
        <div
          className="flex items-center gap-1 rounded-lg bg-background p-0.5 [&_button[aria-pressed=true]]:bg-primary/15 [&_button[aria-pressed=true]]:text-primary"
          role="group"
          aria-label={strings.publish.openWeb}
        >
          <Button
            size="icon-sm"
            variant={mode === "desktop" ? "secondary" : "ghost"}
            aria-pressed={mode === "desktop"}
            aria-label={strings.publish.previewDesktop}
            title={strings.publish.previewDesktop}
            onClick={() => setMode("desktop")}
          >
            <MonitorIcon />
          </Button>
          <Button
            size="icon-sm"
            variant={mode === "mobile" ? "secondary" : "ghost"}
            aria-pressed={mode === "mobile"}
            aria-label={strings.publish.previewMobile}
            title={strings.publish.previewMobile}
            onClick={() => setMode("mobile")}
          >
            <SmartphoneIcon />
          </Button>
        </div>

        <form
          className="flex min-w-0 flex-1 items-center gap-1"
          onSubmit={(event) => {
            event.preventDefault();
            applyAddress();
          }}
        >
          <Input
            id="preview-address"
            aria-label={strings.publish.previewUrl}
            aria-invalid={urlError || undefined}
            title={strings.publish.previewUrlHint}
            value={draftUrl}
            placeholder={strings.publish.previewUrlPlaceholder}
            onChange={(event) => {
              setDraftUrl(event.target.value);
              if (urlError) setUrlError(false);
            }}
            onFocus={(event) => event.currentTarget.select()}
            onKeyDown={(event) => {
              if (event.key === "Escape") {
                event.preventDefault();
                event.stopPropagation();
                setDraftUrl(url);
                setUrlError(false);
                event.currentTarget.blur();
              }
            }}
            className={cn(
              "h-8 min-w-0 flex-1 bg-background font-mono text-[10.5px]",
              urlError && "border-destructive focus-visible:ring-destructive/30",
            )}
            autoComplete="off"
            spellCheck={false}
          />
          <Button
            type="submit"
            size="icon-sm"
            variant={draftUrl.trim() !== url ? "secondary" : "ghost"}
            className="shrink-0 text-muted-foreground hover:text-foreground"
            aria-label={strings.publish.previewUrlGo}
            title={strings.publish.previewUrlGo}
          >
            <ArrowRightIcon />
          </Button>
        </form>

        <WebCheckpoints
          projectId={project.id}
          onRestored={() => setReloads((count) => count + 1)}
          renderActions={({ save, history, busy, saving }) => (
            <Menu.Root>
              <Menu.Trigger
                render={<Button size="icon-sm" variant="ghost" />}
                className="relative text-muted-foreground hover:text-foreground"
                aria-label="Menú del visor"
                title="Menú del visor"
              >
                <MenuIcon />
                {diagnosticErrors.length > 0 && (
                  <span className="absolute right-0 top-0 grid min-w-3.5 place-items-center rounded-full bg-destructive px-1 text-[9px] font-medium leading-3.5 text-destructive-foreground">
                    {diagnosticErrors.length > 9 ? "9+" : diagnosticErrors.length}
                  </span>
                )}
              </Menu.Trigger>
              <Menu.Portal>
                <Menu.Positioner ref={setMenuPositioner} className="z-50" align="end" sideOffset={5}>
                  <Menu.Popup
                    data-slot="preview-menu"
                    aria-label="Menú del visor"
                    className="max-h-[var(--available-height)] min-w-56 overflow-auto rounded-xl border border-border bg-popover p-1.5 text-popover-foreground shadow-lg outline-none"
                    onKeyDown={(event) => {
                      if (event.key === "Escape") event.stopPropagation();
                    }}
                  >
                    <Menu.Item className={menuItemClass} disabled={busy} onClick={save}>
                      <SaveIcon />
                      {saving ? strings.webCheckpoints.saving : strings.webCheckpoints.save}
                    </Menu.Item>
                    <Menu.Item className={menuItemClass} onClick={history}>
                      <HistoryIcon /> {strings.webCheckpoints.history}
                    </Menu.Item>
                    <Menu.Separator className="my-1 h-px bg-border" />
                    <Menu.Item
                      className={menuItemClass}
                      onClick={() => setShowDiagnostics((current) => !current)}
                    >
                      <BugIcon /> {strings.publish.diagnosticsTitle}
                      {diagnosticErrors.length > 0 && (
                        <span className="ml-auto text-destructive">{diagnosticErrors.length}</span>
                      )}
                    </Menu.Item>
                    <Menu.Item
                      className={menuItemClass}
                      disabled={capture.isPending}
                      onClick={() => capture.mutate()}
                    >
                      <CameraIcon /> {strings.publish.capture}
                    </Menu.Item>
                    <Menu.Separator className="my-1 h-px bg-border" />
                    <Menu.Item
                      className={menuItemClass}
                      disabled={!webviewLabel || clearCache.isPending}
                      onClick={() => setConfirmClear(true)}
                    >
                      <Trash2Icon /> {clearCache.isPending ? "Borrando…" : "Borrar caché y cookies"}
                    </Menu.Item>
                  </Menu.Popup>
                </Menu.Positioner>
              </Menu.Portal>
            </Menu.Root>
          )}
        />
        <Button
          size="icon-sm"
          variant="ghost"
          className="text-muted-foreground hover:text-foreground"
          aria-label={strings.publish.previewReload}
          title={strings.publish.previewReload}
          onClick={() => setReloads((count) => count + 1)}
        >
          <RefreshCwIcon />
        </Button>
        <Button
          size="icon-sm"
          variant="ghost"
          className="text-muted-foreground hover:text-foreground"
          aria-label={strings.publish.stopServer}
          title={strings.publish.stopServer}
          onClick={() => stop.mutate()}
          disabled={stop.isPending}
        >
          <SquareIcon />
        </Button>
        <Button
          size="icon-sm"
          variant="ghost"
          className="text-muted-foreground hover:text-foreground"
          aria-label={strings.common.close}
          title={strings.common.close}
          onClick={closeViewer}
        >
          <XIcon />
        </Button>
      </header>

      <Dialog
        open={confirmClear}
        onOpenChange={(open) => {
          if (!clearCache.isPending) setConfirmClear(open);
        }}
      >
        <DialogContent className="sm:max-w-sm" showCloseButton={!clearCache.isPending}>
          <DialogHeader>
            <span className="mb-1 grid size-10 place-items-center rounded-xl bg-destructive/10 text-destructive">
              <Trash2Icon className="size-5" />
            </span>
            <DialogTitle>¿Borrar caché y cookies?</DialogTitle>
            <DialogDescription>
              Se limpiará la caché del visor y se borrarán las cookies del sitio abierto.
              La página se recargará y es posible que tengas que iniciar sesión de nuevo.
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" disabled={clearCache.isPending} onClick={() => setConfirmClear(false)}>
              Cancelar
            </Button>
            <Button
              variant="destructive"
              disabled={clearCache.isPending || !webviewLabel}
              onClick={() => webviewLabel && clearCache.mutate(webviewLabel)}
            >
              {clearCache.isPending ? "Borrando…" : "Borrar y recargar"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {capture.isError && (
        <div className="flex shrink-0 items-center gap-2 border-b border-border px-3 py-1.5">
          <p className="min-w-0 flex-1 text-[11px] text-destructive" role="alert">
            {toAppError(capture.error).message}
          </p>
          <Button size="icon-xs" variant="ghost" aria-label={strings.publish.captureDismiss} onClick={() => capture.reset()}>
            <XIcon />
          </Button>
        </div>
      )}
      {screenshot && (
        <div className="flex shrink-0 flex-wrap items-center gap-1.5 border-b border-border px-3 py-1.5">
          <p className="min-w-0 flex-1 text-[11px] text-muted-foreground" role="status">
            {copyStatus === "copied" ? strings.publish.captureCopied
              : copyStatus === "failed" ? strings.publish.captureCopyFailed
              : strings.publish.captureSaved}
          </p>
          <Button size="xs" variant="outline" onClick={() => void copyCapture(screenshot.pngBase64)}>
            {strings.publish.captureCopy}
          </Button>
          <Button size="xs" variant="ghost" onClick={() => void api.openProjectPath(project.id, screenshot.path).catch(notifyOpenError)}>
            {strings.publish.captureOpen}
          </Button>
          <Button size="icon-xs" variant="ghost" aria-label={strings.publish.captureDismiss} onClick={() => capture.reset()}>
            <XIcon />
          </Button>
        </div>
      )}

      {showDiagnostics ? (
        <div className="flex max-h-44 shrink-0 flex-col border-b border-border bg-card/70 px-3 py-2">
          <div className="flex items-center justify-between gap-2">
            <p className="text-[11px] font-medium">
              {strings.publish.diagnosticsTitle}
              {diagnosticErrors.length > 0
                ? ` · ${diagnosticErrors.length}`
                : ""}
            </p>
            <div className="flex items-center gap-1">
              <Button
                size="xs"
                variant="ghost"
                disabled={diagnosticErrors.length === 0}
                onClick={() => void copyDiagnostics(diagnosticErrors)}
              >
                <CopyIcon aria-hidden="true" />
                {diagnosticErrors.length > 1 ? "Copiar todo" : "Copiar error"}
              </Button>
              <Button
                size="icon-xs"
                variant="ghost"
                className="text-muted-foreground hover:text-foreground"
                aria-label={strings.publish.diagnosticsClear}
                title={strings.publish.diagnosticsClear}
                disabled={diagnosticErrors.length === 0}
                onClick={() => void clearDiagnostics()}
              >
                <Trash2Icon />
              </Button>
              <Button
                size="icon-xs"
                variant="ghost"
                className="text-muted-foreground hover:text-foreground"
                aria-label={strings.common.close}
                title={strings.common.close}
                onClick={() => setShowDiagnostics(false)}
              >
                <XIcon />
              </Button>
            </div>
          </div>
          {diagnosticErrors.length === 0 ? (
            <p className="mt-1 text-[11px] text-muted-foreground">
              {diagnostics.isError ? strings.publish.diagnosticsUnavailable : strings.publish.diagnosticsEmpty}
            </p>
          ) : (
            <ul className="mt-1 min-h-0 divide-y divide-border overflow-auto font-mono text-[10.5px] leading-relaxed">
              {diagnosticErrors.map((error, index) => (
                <li
                  key={`${index}-${error.slice(0, 24)}`}
                  className="flex items-start gap-1 py-1 text-muted-foreground"
                >
                  <span className="min-w-0 flex-1 whitespace-pre-wrap break-words select-text">{error}</span>
                  {diagnosticErrors.length > 1 && (
                    <Button
                      size="icon-xs"
                      variant="ghost"
                      aria-label={`Copiar error ${index + 1}`}
                      title="Copiar este error"
                      onClick={() => void copyDiagnostics([error])}
                    >
                      <CopyIcon aria-hidden="true" />
                    </Button>
                  )}
                </li>
              ))}
            </ul>
          )}
        </div>
      ) : null}

      <div className="flex min-h-0 flex-1">
        {mode === "mobile" ? (
          <div
            role="separator"
            aria-orientation="vertical"
            aria-label={strings.publish.previewResize}
            aria-valuemin={MIN_MOBILE_PREVIEW_WIDTH}
            aria-valuemax={2400}
            aria-valuenow={Math.round(mobileWidth)}
            title={strings.publish.previewResizeHint}
            tabIndex={0}
            onPointerDown={beginResize}
            onPointerMove={updateResize}
            onPointerUp={endResize}
            onPointerCancel={endResize}
            onDoubleClick={() =>
              setMobileWidth(DEFAULT_MOBILE_PREVIEW_WIDTH)
            }
            onKeyDown={(event) => {
              if (event.key === "ArrowLeft") {
                event.preventDefault();
                setMobileWidth(mobileWidth + 24);
              } else if (event.key === "ArrowRight") {
                event.preventDefault();
                setMobileWidth(mobileWidth - 24);
              } else if (event.key === "Home") {
                event.preventDefault();
                setMobileWidth(DEFAULT_MOBILE_PREVIEW_WIDTH);
              }
            }}
            className={cn(
              "group flex w-2.5 shrink-0 cursor-col-resize touch-none select-none items-center justify-center border-r border-border/60 bg-card/40 transition-colors hover:bg-primary/10 focus-visible:outline-2 focus-visible:outline-ring",
              resizing && "bg-primary/15",
            )}
          >
            <span
              aria-hidden="true"
              className={cn(
                "h-10 w-0.5 rounded-full bg-border transition-colors group-hover:bg-primary",
                resizing && "bg-primary",
              )}
            />
          </div>
        ) : null}
        <div
          className={cn(
            "min-h-0 min-w-0 flex-1",
            mode === "mobile" && "p-2 pt-1.5",
          )}
        >
          <div
            className={cn(
              "h-full w-full",
              mode === "mobile" &&
                "rounded-[20px] bg-border/70 p-[3px] shadow-[0_10px_30px_-14px_rgba(0,0,0,0.5)]",
            )}
          >
            <div
              ref={stageRef}
              className={cn(
                "h-full w-full bg-background",
                mode === "mobile" && "rounded-[17px]",
              )}
            />
          </div>
        </div>
      </div>
    </section>
  );
}
