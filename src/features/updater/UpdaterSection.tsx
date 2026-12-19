import { useEffect } from "react";
import { DownloadIcon, Loader2Icon, RefreshCwIcon } from "lucide-react";

import { Button } from "@/components/ui/button";
import { strings } from "@/lib/strings";
import { useAppUpdaterStore } from "./updater-store";

export function UpdaterSection() {
  const status = useAppUpdaterStore((state) => state.status);
  const currentVersion = useAppUpdaterStore((state) => state.currentVersion);
  const availableVersion = useAppUpdaterStore((state) => state.availableVersion);
  const releaseNotes = useAppUpdaterStore((state) => state.releaseNotes);
  const progress = useAppUpdaterStore((state) => state.progress);
  const error = useAppUpdaterStore((state) => state.error);
  const loadCurrentVersion = useAppUpdaterStore(
    (state) => state.loadCurrentVersion,
  );
  const checkForUpdates = useAppUpdaterStore((state) => state.checkForUpdates);
  const downloadAndInstall = useAppUpdaterStore(
    (state) => state.downloadAndInstall,
  );

  useEffect(() => {
    void loadCurrentVersion();
  }, [loadCurrentVersion]);

  const busy =
    status === "checking" ||
    status === "downloading" ||
    status === "installing";

  return (
    <section className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="space-y-0.5">
          <h3 className="font-heading text-base">{strings.updater.title}</h3>
          {currentVersion ? (
            <p className="text-[12px] text-muted-foreground">
              {strings.updater.currentVersion}:{" "}
              <span className="font-mono text-foreground">
                v{currentVersion}
              </span>
            </p>
          ) : null}
        </div>

        <Button
          size="sm"
          variant="outline"
          disabled={busy}
          onClick={() => void checkForUpdates({ silent: false })}
        >
          {status === "checking" ? (
            <Loader2Icon aria-hidden="true" className="size-3.5 animate-spin" />
          ) : (
            <RefreshCwIcon aria-hidden="true" className="size-3.5" />
          )}
          {status === "checking"
            ? strings.updater.checking
            : strings.updater.check}
        </Button>
      </div>

      {status === "upToDate" ? (
        <p role="status" className="text-[12.5px] text-muted-foreground">
          {strings.updater.upToDate}
        </p>
      ) : null}

      {status === "available" && availableVersion ? (
        <div className="space-y-2.5 rounded-lg bg-muted/40 p-3 text-[13px]">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="font-medium">
              {strings.updater.available}:{" "}
              <span className="font-mono">v{availableVersion}</span>
            </p>
            <Button size="sm" onClick={() => void downloadAndInstall()}>
              <DownloadIcon aria-hidden="true" className="size-3.5" />
              {strings.updater.installAction}
            </Button>
          </div>
          {releaseNotes ? (
            <p className="max-h-36 overflow-y-auto whitespace-pre-wrap text-[12px] leading-relaxed text-muted-foreground">
              {releaseNotes}
            </p>
          ) : null}
        </div>
      ) : null}

      {status === "downloading" || status === "installing" ? (
        <div role="status" className="space-y-2 rounded-lg bg-muted/40 p-3">
          <div className="flex items-center justify-between gap-2 text-[12.5px]">
            <span className="flex items-center gap-2 text-foreground">
              <Loader2Icon
                aria-hidden="true"
                className="size-3.5 animate-spin text-primary"
              />
              {status === "installing"
                ? strings.updater.installing
                : strings.updater.downloading}
            </span>
            {progress !== null ? (
              <span className="font-mono text-[11.5px] tabular-nums text-muted-foreground">
                {progress}%
              </span>
            ) : null}
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-muted">
            <div
              className="h-full rounded-full bg-primary transition-[width] duration-200 ease-out"
              style={{ width: `${progress ?? 35}%` }}
            />
          </div>
        </div>
      ) : null}

      {status === "error" && error ? (
        <p role="alert" className="text-[12.5px] text-destructive">
          {error}
        </p>
      ) : null}
    </section>
  );
}
