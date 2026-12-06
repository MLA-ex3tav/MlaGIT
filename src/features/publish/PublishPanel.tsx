import { useEffect, useRef, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { openPath, openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ProviderIcon } from "@/components/brand-icon";
import { ErrorState, LoadingState } from "@/components/state";
import { api, toAppError } from "@/lib/api";
import type {
  BuildResult,
  Project,
  ProviderDeployResult,
  ProviderId,
  PublishedRelease,
} from "@/lib/bindings";
import { fileName, formatDateTime, providerLabels } from "@/lib/format";
import { strings } from "@/lib/strings";
import { bumpVersion } from "@/lib/version";

import { useLastVersion, usePublishInfo } from "./hooks";

export function PublishPanel({ project }: { project: Project }) {
  const queryClient = useQueryClient();
  const info = usePublishInfo(project.id);
  const last = useLastVersion(project.id);
  const initialized = useRef(false);

  const [version, setVersion] = useState("");
  const [buildResult, setBuildResult] = useState<BuildResult | null>(null);
  const [release, setRelease] = useState<PublishedRelease | null>(null);
  const [deployResult, setDeployResult] =
    useState<ProviderDeployResult | null>(null);
  const [signingKey, setSigningKey] = useState("");
  const [signingPassword, setSigningPassword] = useState("");

  useEffect(() => {
    if (initialized.current || !info.isFetched || !last.isFetched) return;
    const suggested =
      (last.data?.version
        ? bumpVersion(last.data.version, "patch")
        : null) ??
      info.data?.version ??
      "";
    if (suggested) setVersion(suggested);
    initialized.current = true;
  }, [info.isFetched, info.data, last.isFetched, last.data]);

  const build = useMutation({
    mutationFn: () => api.publishBuild(project.id),
    onSuccess: (result) => {
      setBuildResult(result);
      if (result.success) toast.success(strings.publish.buildOk);
      else toast.error(strings.publish.buildFailed);
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const publishRelease = useMutation({
    mutationFn: () => api.publishRelease(project.id, releaseTag),
    onSuccess: (created) => {
      setRelease(created);
      toast.success(
        created.uploaded.length > 0
          ? `${strings.publish.released} · ${created.uploaded.length} archivos subidos`
          : strings.publish.released,
      );
      void queryClient.invalidateQueries({
        queryKey: ["publish", project.id],
      });
      void queryClient.invalidateQueries({ queryKey: ["github"] });
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const deploy = useMutation({    mutationFn: (providerId: ProviderId) =>
      api.providersDeploy(project.id, providerId),
    onSuccess: (result) => {
      setDeployResult(result);
      if (result.triggered) {
        toast.success(result.message);
      } else {
        toast.info(result.message);
        if (result.url) void openUrl(result.url);
      }
      void queryClient.invalidateQueries({
        queryKey: ["providers", "deploys", project.id],
      });
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const saveSigning = useMutation({
    mutationFn: () =>
      api.publishSetSigning(
        project.id,
        signingKey,
        signingPassword || undefined,
      ),
    onSuccess: () => {
      toast.success(strings.publish.signingSaved);
      setSigningKey("");
      setSigningPassword("");
      void queryClient.invalidateQueries({
        queryKey: ["publish", project.id],
      });
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const clearSigning = useMutation({
    mutationFn: () => api.publishClearSigning(project.id),
    onSuccess: () => {
      setSigningKey("");
      setSigningPassword("");
      void queryClient.invalidateQueries({
        queryKey: ["publish", project.id],
      });
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const isWeb = info.data?.isWeb ?? false;
  const versionLabel = version.trim() ? ` v${version.trim()}` : "";
  const tagPrefix = last.data?.version?.startsWith("v") ? "v" : "";
  const releaseTag = `${tagPrefix}${version.trim()}`;
  const canBuild = Boolean(info.data?.buildCommand);

  if (info.isLoading) {
    return (
      <section className="rounded-xl bg-muted/20 p-2">
        <LoadingState />
      </section>
    );
  }

  if (info.isError) {
    return (
      <section className="rounded-xl bg-muted/20 p-2">
        <ErrorState
          error={info.error}
          onRetry={() => void info.refetch()}
        />
      </section>
    );
  }

  return (
    <section className="space-y-3 rounded-xl bg-muted/20 p-4">
      <div className="flex items-center justify-between gap-2">
        <h3 className="text-sm font-semibold">
          {isWeb ? strings.publish.deployTitle : strings.publish.title}
        </h3>
      </div>

      {last.data?.version ? (
        <p className="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
          <span>{strings.publish.lastPublished}:</span>
          <span className="font-mono text-foreground">
            {last.data.version}
          </span>
          {last.data.source ? <span>· {last.data.source}</span> : null}
          {last.data.url ? (
            <button
              type="button"
              className="underline underline-offset-2 hover:text-foreground"
              onClick={() => void openUrl(last.data?.url as string)}
            >
              {strings.publish.view}
            </button>
          ) : null}
        </p>
      ) : null}

      {info.data?.lastCompiledVersion ? (
        <p className="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
          <span>{strings.publish.lastCompiled}:</span>
          <span className="font-mono text-foreground">
            {info.data.lastCompiledVersion}
          </span>
          {info.data.lastCompiledAt ? (
            <span>· {formatDateTime(info.data.lastCompiledAt)}</span>
          ) : null}
          {info.data.lastCompiledDir ? (
            <button
              type="button"
              className="underline underline-offset-2 hover:text-foreground"
              onClick={() =>
                void openPath(
                  info.data?.lastCompiledDir as string,
                ).catch(() => undefined)
              }
            >
              {strings.publish.openFolder}
            </button>
          ) : null}
        </p>
      ) : null}

      {isWeb ? (
        <>
          <p className="text-xs text-muted-foreground">
            {strings.publish.deployHint}
          </p>

          {info.data && info.data.webProviders.length === 0 ? (
            <p className="text-sm text-muted-foreground">
              {strings.publish.noWebProvider}
            </p>
          ) : (
            <div className="flex flex-wrap gap-2">
              {info.data?.webProviders.map((providerId) => (
                <Button
                  key={providerId}
                  className="gap-1.5"
                  onClick={() => deploy.mutate(providerId)}
                  disabled={deploy.isPending}
                >
                  <ProviderIcon provider={providerId} className="size-3.5" />
                  {strings.publish.deployIn} {providerLabels[providerId]}
                </Button>
              ))}
            </div>
          )}

          {deployResult ? (
            <p className="text-sm">
              {deployResult.message}
              {deployResult.url ? (
                <>
                  {" · "}
                  <button
                    type="button"
                    className="underline underline-offset-2"
                    onClick={() => void openUrl(deployResult.url as string)}
                  >
                    {strings.publish.panel}
                  </button>
                </>
              ) : null}
            </p>
          ) : null}
        </>
      ) : (
        <>
          {last.data?.version ? (
            <div className="flex flex-wrap items-center gap-1 text-xs">
              <span className="text-muted-foreground">
                {strings.publish.suggest}
              </span>
              {(["patch", "minor", "major"] as const).map((kind) => {
                const suggested = bumpVersion(last.data?.version, kind);
                if (!suggested) return null;
                const label =
                  kind === "patch"
                    ? strings.publish.patch
                    : kind === "minor"
                      ? strings.publish.minor
                      : strings.publish.major;
                return (
                  <Button
                    key={kind}
                    size="xs"
                    variant="outline"
                    onClick={() => setVersion(suggested)}
                  >
                    {label} {suggested}
                  </Button>
                );
              })}
            </div>
          ) : null}

          {info.data?.requiresSigning ? (
            <div className="space-y-2 rounded-md bg-muted/30 p-3">
              <div className="flex items-center justify-between gap-2">
                <p className="text-xs font-medium">
                  {strings.publish.signingTitle}
                </p>
                {info.data.signingConfigured ? (
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() => clearSigning.mutate()}
                    disabled={clearSigning.isPending}
                  >
                    {strings.publish.removeSigning}
                  </Button>
                ) : null}
              </div>

              {info.data.signingConfigured ? (
                <p className="text-xs text-muted-foreground">
                  {strings.publish.signingConfigured}
                </p>
              ) : (
                <>
                  <p className="text-xs text-muted-foreground">
                    {strings.publish.signingRequired}
                  </p>
                  <textarea
                    className="min-h-16 w-full resize-y rounded-md border bg-background p-2 font-mono text-xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
                    placeholder={strings.publish.signingKeyPlaceholder}
                    aria-label={strings.publish.signingKeyPlaceholder}
                    value={signingKey}
                    onChange={(event) => setSigningKey(event.target.value)}
                    spellCheck={false}
                  />
                  <Input
                    type="password"
                    autoComplete="off"
                    placeholder={strings.publish.signingPasswordPlaceholder}
                    value={signingPassword}
                    onChange={(event) =>
                      setSigningPassword(event.target.value)
                    }
                  />
                  <p className="text-[11px] text-muted-foreground">
                    {strings.publish.signingHint}
                  </p>
                  <div className="flex justify-end">
                    <Button
                      size="xs"
                      onClick={() => saveSigning.mutate()}
                      disabled={saveSigning.isPending || !signingKey.trim()}
                    >
                      {saveSigning.isPending
                        ? strings.common.working
                        : strings.publish.saveSigning}
                    </Button>
                  </div>
                </>
              )}
            </div>
          ) : null}

          <div className="flex flex-wrap items-end gap-2">
            <div className="space-y-1">
              <Label htmlFor="publish-version">
                {strings.publish.version}
              </Label>
              <Input
                id="publish-version"
                className="w-32"
                value={version}
                placeholder="1.0.0"
                onChange={(event) => setVersion(event.target.value)}
              />
            </div>
            <Button
              variant="outline"
              onClick={() => build.mutate()}
              disabled={build.isPending || !canBuild}
            >
              {build.isPending
                ? strings.publish.building
                : `${strings.publish.build}${versionLabel}`}
            </Button>
            <Button
              onClick={() => publishRelease.mutate()}
              disabled={publishRelease.isPending || !version.trim()}
            >
              {publishRelease.isPending
                ? strings.publish.releasing
                : `${strings.publish.release} ${releaseTag}`}
            </Button>
          </div>

          <p className="truncate text-xs text-muted-foreground">
            {strings.publish.command}:{" "}
            <span className="font-mono">
              {info.data?.buildCommand ?? "—"}
            </span>
          </p>

          {["capacitor", "expo", "react-native", "flutter"].includes(
            info.data?.kind ?? "",
          ) ? (
            <p className="text-xs text-muted-foreground">
              {strings.publish.mobileHint}
            </p>
          ) : null}

          {info.data?.version &&
          version.trim() &&
          info.data.version !== version.trim().replace(/^v/i, "") ? (
            <p className="text-xs text-amber-500">
              {strings.publish.versionMismatch
                .replace("{project}", info.data.version)
                .replace("{publish}", version.trim())}
            </p>
          ) : null}

          {info.data && !canBuild ? (
            <p className="text-sm text-destructive">
              {strings.publish.noCommand}
            </p>
          ) : null}

          {buildResult ? (
            <div className="space-y-1">
              <p
                className={
                  buildResult.success
                    ? "text-sm text-emerald-500"
                    : "text-sm text-red-500"
                }
              >
                {buildResult.success
                  ? strings.publish.buildOk
                  : strings.publish.buildFailed}{" "}
                · {(buildResult.durationMs / 1000).toFixed(1)}s · exit{" "}
                {buildResult.exitCode ?? "?"}
              </p>
              <pre className="max-h-48 overflow-auto whitespace-pre-wrap rounded-md border bg-muted/30 p-2 font-mono text-xs">
                {buildResult.output || "—"}
              </pre>
              {buildResult.artifacts.length > 0 ? (
                <p className="text-xs text-muted-foreground">
                  {strings.publish.artifacts}:{" "}
                  {buildResult.artifacts.map(fileName).join(", ")}
                </p>
              ) : null}
              {buildResult.artifactsDir ? (
                <p className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                  <span>{strings.publish.savedTo}</span>
                  <span className="min-w-0 truncate font-mono">
                    {buildResult.artifactsDir}
                  </span>
                  <button
                    type="button"
                    className="underline underline-offset-2"
                    onClick={() =>
                      void openPath(
                        buildResult.artifactsDir as string,
                      ).catch(() => undefined)
                    }
                  >
                    {strings.publish.openFolder}
                  </button>
                </p>
              ) : null}
            </div>
          ) : null}

          {release ? (
            <div className="space-y-1 text-sm">
              <p>
                {strings.publish.released} ·{" "}
                <button
                  type="button"
                  className="underline underline-offset-2"
                  onClick={() => void openUrl(release.release.url)}
                >
                  {release.release.tag}
                </button>
              </p>
              {release.uploaded.length > 0 ? (
                <p className="text-xs text-muted-foreground">
                  {strings.publish.uploaded}: {release.uploaded.join(", ")}
                </p>
              ) : null}
              {release.errors.length > 0 ? (
                <p className="text-xs text-destructive">
                  {release.errors.join(" · ")}
                </p>
              ) : null}
            </div>
          ) : null}
        </>
      )}
    </section>
  );
}
