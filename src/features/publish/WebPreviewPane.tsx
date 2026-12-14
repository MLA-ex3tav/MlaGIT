import { useEffect, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { LogicalPosition, LogicalSize } from "@tauri-apps/api/dpi";
import { Webview, getAllWebviews } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  BugIcon,
  CameraIcon,
  MonitorIcon,
  RefreshCwIcon,
  SmartphoneIcon,
  SquareIcon,
  Trash2Icon,
  XIcon,
} from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { api, toAppError } from "@/lib/api";
import type { Project } from "@/lib/bindings";
import { notifyOpenError } from "@/lib/notify";
import { strings } from "@/lib/strings";

import { usePreviewStore } from "./preview-store";
import { WebCheckpoints } from "./WebCheckpoints";

const modalSelector = '[data-slot="dialog-overlay"]';

/**
 * The dev server renders in a child webview of the
 * main window (top-level pages sending X-Frame-Options still work), positioned
 * exactly over the empty stage below the thin control bar.
 */
export function WebPreviewPane({
  project,
  url,
}: {
  project: Project;
  url: string;
}) {
  const close = usePreviewStore((state) => state.close);
  const mode = usePreviewStore((state) => state.mode);
  const setMode = usePreviewStore((state) => state.setMode);
  const queryClient = useQueryClient();
  const [reloads, setReloads] = useState(0);
  const [webviewLabel, setWebviewLabel] = useState<string | null>(null);
  const [showDiagnostics, setShowDiagnostics] = useState(false);
  const [copyStatus, setCopyStatus] = useState<"copied" | "failed" | null>(null);
  const stageRef = useRef<HTMLDivElement | null>(null);

  const diagnostics = useQuery({
    queryKey: ["preview", "diagnostics", webviewLabel],
    queryFn: () => api.previewDiagnostics(webviewLabel as string),
    enabled: Boolean(webviewLabel),
    refetchInterval: 5000,
    retry: false,
  });
  const diagnosticErrors = diagnostics.data ?? [];

  const clearDiagnostics = async () => {
    if (!webviewLabel) return;
    await api
      .previewDiagnostics(webviewLabel, true)
      .then((errors) => {
        queryClient.setQueryData(["preview", "diagnostics", webviewLabel], errors);
      })
      .catch(() => toast.error(strings.publish.diagnosticsUnavailable));
  };

  const capture = useMutation({
    mutationFn: () => {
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
        void webview
          .setPosition(new LogicalPosition(rect.x, rect.y))
          .catch(() => undefined);
        void webview
          .setSize(new LogicalSize(rect.width, rect.height))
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
  useEffect(() => {
    if (!webviewLabel) return;
    void api
      .previewTouchCursor(webviewLabel, mode === "mobile")
      .catch(() => undefined);
  }, [webviewLabel, mode]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (
        event.key === "Escape" &&
        !event.defaultPrevented &&
        !document.querySelector(modalSelector)
      ) {
        close();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [close]);

  return (
    <section
      aria-label={strings.publish.openWeb}
      className={`flex h-full min-w-0 shrink-0 flex-col overflow-hidden bg-background transition-[width] duration-300 ease-in-out motion-reduce:transition-none ${
        mode === "mobile" ? "w-[min(610px,100%)]" : "w-full"
      }`}
    >
      <header className="flex h-12 shrink-0 items-center gap-1.5 border-b border-border bg-card/60 pl-3 pr-2">
        <div
          className="flex items-center gap-1"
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

        <span
          className="min-w-0 flex-1 truncate px-2 font-mono text-[10.5px] text-muted-foreground"
          title={url}
        >
          {url}
        </span>

        <WebCheckpoints
          projectId={project.id}
          compact
          onRestored={() => setReloads((count) => count + 1)}
        />
        <Button
          size="icon-sm"
          variant={showDiagnostics ? "secondary" : "ghost"}
          className="text-muted-foreground hover:text-foreground"
          aria-label={strings.publish.diagnosticsTitle}
          aria-pressed={showDiagnostics}
          title={strings.publish.diagnosticsTitle}
          onClick={() => setShowDiagnostics((current) => !current)}
        >
          <span className="relative flex">
            <BugIcon />
            {diagnosticErrors.length > 0 ? (
              <span className="absolute -right-1.5 -top-1.5 grid min-w-3.5 place-items-center rounded-full bg-destructive px-1 text-[9px] font-medium leading-3.5 text-destructive-foreground">
                {diagnosticErrors.length > 9 ? "9+" : diagnosticErrors.length}
              </span>
            ) : null}
          </span>
        </Button>
        <Button
          size="icon-sm"
          variant="ghost"
          className="text-muted-foreground hover:text-foreground"
          aria-label={strings.publish.capture}
          title={strings.publish.capture}
          onClick={() => capture.mutate()}
          disabled={capture.isPending}
        >
          <CameraIcon />
        </Button>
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
          onClick={() => close()}
        >
          <XIcon />
        </Button>
      </header>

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
        <div className="max-h-44 shrink-0 overflow-auto border-b border-border bg-card/70 px-3 py-2">
          <div className="flex items-center justify-between gap-2">
            <p className="text-[11px] font-medium">
              {strings.publish.diagnosticsTitle}
              {diagnosticErrors.length > 0
                ? ` · ${diagnosticErrors.length}`
                : ""}
            </p>
            <div className="flex items-center gap-1">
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
            <ul className="mt-1 space-y-1 font-mono text-[10.5px] leading-relaxed">
              {diagnosticErrors.slice().reverse().map((error, index) => (
                <li
                  key={`${index}-${error.slice(0, 24)}`}
                  className="whitespace-pre-wrap break-words text-muted-foreground"
                >
                  {error}
                </li>
              ))}
            </ul>
          )}
        </div>
      ) : null}

      <div ref={stageRef} className="min-h-0 flex-1 bg-white" />
    </section>
  );
}
