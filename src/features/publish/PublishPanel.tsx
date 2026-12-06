import { useEffect, useRef, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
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
import { cn } from "@/lib/utils";

import { useLastVersion, usePublishInfo } from "./hooks";

function InlineLink({
  children,
  onClick,
}: {
  children: React.ReactNode;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      className="text-foreground underline decoration-border underline-offset-4 transition-colors hover:decoration-foreground"
      onClick={onClick}
    >
      {children}
    </button>
  );
}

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

  const deploy = useMutation({
    mutationFn: (providerId: ProviderId) =>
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

  const importSigning = useMutation({
    mutationFn: ({ path, password }: { path: string; password?: string }) =>
      api.publishImportSigning(project.id, path, password),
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

  const generateSigning = useMutation({
    mutationFn: () => api.publishGenerateSigning(project.id),
    onSuccess: () => {
      toast.success(strings.publish.generated);
      setSigningPassword("");
      void queryClient.invalidateQueries({
        queryKey: ["publish", project.id],
      });
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const pickSigningFile = async () => {
    const selected = await openDialog({
      multiple: false,
      directory: false,
      filters: [{ name: "Clave de Tauri", extensions: ["key", "txt"] }],
    });
    if (typeof selected === "string") {
      importSigning.mutate({
        path: selected,
        password: signingPassword || undefined,
      });
    }
  };

  const isWeb = info.data?.isWeb ?? false;
  const versionLabel = version.trim() ? ` v${version.trim()}` : "";
  const tagPrefix = last.data?.version?.startsWith("v") ? "v" : "";
  const releaseTag = `${tagPrefix}${version.trim()}`;
  const canBuild = Boolean(info.data?.buildCommand);

  if (info.isLoading) {
    return (
      <section className="border-b border-border/70 pb-6">
        <LoadingState />
      </section>
    );
  }

  if (info.isError) {
    return (
      <section className="border-b border-border/70 pb-6">
        <ErrorState error={info.error} onRetry={() => void info.refetch()} />
      </section>
    );
  }

  return (
    <section className="animate-enter border-b border-border/70 pb-8">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h2 className="font-heading text-[28px] leading-none">
            {isWeb ? strings.publish.deployTitle : strings.publish.title}
          </h2>
          <p className="mt-2 max-w-xl text-[12.5px] leading-relaxed text-muted-foreground">
            {isWeb ? strings.publish.deployHint : strings.publish.releaseHint}
          </p>
        </div>
      </div>

      <div className="mt-4 flex flex-wrap gap-x-8 gap-y-2 border-y border-border/60 py-2.5 text-[11.5px] text-muted-foreground">
        {last.data?.version ? (
          <p className="flex flex-wrap items-center gap-1.5">
            <span>{strings.publish.lastPublished}</span>
            <span className="font-mono tabular-nums text-foreground">
              {last.data.version}
            </span>
            {last.data.source ? <span>· {last.data.source}</span> : null}
            {last.data.url ? (
              <InlineLink
                onClick={() => void openUrl(last.data?.url as string)}
              >
                {strings.publish.view}
              </InlineLink>
            ) : null}
          </p>
        ) : (
          <p>{strings.publish.lastPublished}: —</p>
        )}

        {info.data?.lastCompiledVersion ? (
          <p className="flex flex-wrap items-center gap-1.5">
            <span>{strings.publish.lastCompiled}</span>
            <span className="font-mono tabular-nums text-foreground">
              {info.data.lastCompiledVersion}
            </span>
            {info.data.lastCompiledAt ? (
              <span>· {formatDateTime(info.data.lastCompiledAt)}</span>
            ) : null}
            {info.data.lastCompiledDir ? (
              <InlineLink
                onClick={() =>
                  void openPath(
                    info.data?.lastCompiledDir as string,
                  ).catch(() => undefined)
                }
              >
                {strings.publish.openFolder}
              </InlineLink>
            ) : null}
          </p>
        ) : null}
      </div>

      {isWeb ? (
        <div className="mt-5 space-y-4">
          {info.data && info.data.webProviders.length === 0 ? (
            <p className="text-[13px] text-muted-foreground">
              {strings.publish.noWebProvider}
            </p>
          ) : (
            <div className="flex flex-wrap gap-2">
              {info.data?.webProviders.map((providerId) => (
                <Button
                  key={providerId}
                  size="lg"
                  className="gap-2"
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
            <p className="text-[13px]">
              {deployResult.message}
              {deployResult.url ? (
                <>
                  {" · "}
                  <InlineLink
                    onClick={() => void openUrl(deployResult.url as string)}
                  >
                    {strings.publish.panel}
                  </InlineLink>
                </>
              ) : null}
            </p>
          ) : null}
        </div>
      ) : (
        <div className="mt-5 grid gap-x-10 gap-y-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,260px)]">
          <div className="space-y-4">
            <div className="flex flex-wrap items-end gap-2.5">
              <div className="space-y-1.5">
                <Label
                  htmlFor="publish-version"
                  className="text-[11px] text-muted-foreground"
                >
                  {strings.publish.version}
                </Label>
                <Input
                  id="publish-version"
                  className="h-10 w-36 font-mono text-[15px] tabular-nums"
                  value={version}
                  placeholder="1.0.0"
                  onChange={(event) => setVersion(event.target.value)}
                />
              </div>
              <Button
                size="lg"
                variant="outline"
                onClick={() => build.mutate()}
                disabled={build.isPending || !canBuild}
              >
                {build.isPending
                  ? strings.publish.building
                  : `${strings.publish.build}${versionLabel}`}
              </Button>
              <Button
                size="lg"
                onClick={() => publishRelease.mutate()}
                disabled={publishRelease.isPending || !version.trim()}
              >
                {publishRelease.isPending
                  ? strings.publish.releasing
                  : `${strings.publish.release} ${releaseTag}`}
              </Button>
            </div>

            {last.data?.version ? (
              <div className="flex flex-wrap items-center gap-1.5 text-[11.5px]">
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
              <div className="space-y-2.5 rounded-lg border border-border/70 bg-card/40 p-3.5">
                <div className="flex items-center justify-between gap-2">
                  <p className="text-[12px] font-medium">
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
                  <p className="text-[11.5px] text-muted-foreground">
                    {strings.publish.signingConfigured}
                  </p>
                ) : (
                  <>
                    <p className="text-[11.5px] leading-relaxed text-muted-foreground">
                      {strings.publish.signingRequired}
                    </p>
                    <textarea
                      className="min-h-16 w-full resize-y rounded-md border border-input bg-background/60 p-2 font-mono text-[11.5px] outline-none transition-colors focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/25"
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
                    {info.data.signingCandidates.length > 0 ? (
                      <div className="space-y-1.5">
                        <p className="text-[10.5px] text-muted-foreground">
                          {strings.publish.keysFound}
                        </p>
                        {info.data.signingCandidates.map((candidate) => (
                          <div
                            key={candidate.path}
                            className="flex items-center gap-2 text-[11.5px]"
                          >
                            <span
                              className="min-w-0 flex-1 truncate font-mono"
                              title={candidate.path}
                            >
                              {fileName(candidate.path)}
                            </span>
                            <span
                              className={
                                candidate.matchesProject
                                  ? "shrink-0 text-success"
                                  : "shrink-0 text-amber-500"
                              }
                            >
                              {candidate.matchesProject
                                ? strings.publish.keyMatches
                                : strings.publish.keyMismatch}
                            </span>
                            <Button
                              size="xs"
                              variant="outline"
                              onClick={() =>
                                importSigning.mutate({
                                  path: candidate.path,
                                  password: signingPassword || undefined,
                                })
                              }
                              disabled={importSigning.isPending}
                            >
                              {strings.publish.useKey}
                            </Button>
                          </div>
                        ))}
                        {!info.data.signingCandidates.some(
                          (candidate) => candidate.matchesProject,
                        ) ? (
                          <p className="text-[10.5px] leading-relaxed text-amber-500">
                            {strings.publish.noMatchingKey}
                          </p>
                        ) : null}
                      </div>
                    ) : null}
                    <div className="flex flex-wrap gap-2">
                      <Button
                        size="xs"
                        variant="outline"
                        onClick={() => void pickSigningFile()}
                        disabled={importSigning.isPending}
                      >
                        {strings.publish.chooseKey}
                      </Button>
                      <Button
                        size="xs"
                        variant="outline"
                        onClick={() => {
                          if (window.confirm(strings.publish.generateConfirm)) {
                            generateSigning.mutate();
                          }
                        }}
                        disabled={generateSigning.isPending}
                      >
                        {generateSigning.isPending
                          ? strings.common.working
                          : strings.publish.generateKey}
                      </Button>
                    </div>
                    <p className="text-[10.5px] leading-relaxed text-muted-foreground">
                      {strings.publish.signingHint}
                    </p>
                    <p className="text-[10.5px] leading-relaxed text-muted-foreground">
                      {strings.publish.generateHint}
                    </p>
                    <div className="flex justify-end">
                      <Button
                        size="sm"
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

            {buildResult ? (
              <div className="space-y-1.5">
                <p
                  className={cn(
                    "text-[13px]",
                    buildResult.success ? "text-success" : "text-destructive",
                  )}
                >
                  {buildResult.success
                    ? strings.publish.buildOk
                    : strings.publish.buildFailed}{" "}
                  · {(buildResult.durationMs / 1000).toFixed(1)}s · exit{" "}
                  {buildResult.exitCode ?? "?"}
                </p>
                <pre className="max-h-48 overflow-auto whitespace-pre-wrap rounded-md border border-border/70 bg-muted/30 p-2.5 font-mono text-[11.5px] leading-relaxed">
                  {buildResult.output || "—"}
                </pre>
                {buildResult.artifacts.length > 0 ? (
                  <p className="text-[11.5px] text-muted-foreground">
                    {strings.publish.artifacts}:{" "}
                    {buildResult.artifacts.map(fileName).join(", ")}
                  </p>
                ) : null}
                {buildResult.artifactsDir ? (
                  <p className="flex flex-wrap items-center gap-2 text-[11.5px] text-muted-foreground">
                    <span>{strings.publish.savedTo}</span>
                    <span className="min-w-0 truncate font-mono">
                      {buildResult.artifactsDir}
                    </span>
                    <InlineLink
                      onClick={() =>
                        void openPath(
                          buildResult.artifactsDir as string,
                        ).catch(() => undefined)
                      }
                    >
                      {strings.publish.openFolder}
                    </InlineLink>
                  </p>
                ) : null}
              </div>
            ) : null}

            {release ? (
              <div className="space-y-1 text-[13px]">
                <p>
                  {strings.publish.released} ·{" "}
                  <InlineLink
                    onClick={() => void openUrl(release.release.url)}
                  >
                    {release.release.tag}
                  </InlineLink>
                </p>
                {release.uploaded.length > 0 ? (
                  <p className="text-[11.5px] text-muted-foreground">
                    {strings.publish.uploaded}: {release.uploaded.join(", ")}
                  </p>
                ) : null}
                {release.errors.length > 0 ? (
                  <p className="text-[11.5px] text-destructive">
                    {release.errors.join(" · ")}
                  </p>
                ) : null}
              </div>
            ) : null}
          </div>

          <aside className="space-y-3 border-t border-border/60 pt-4 lg:border-l lg:border-t-0 lg:pl-8 lg:pt-0">
            <div>
              <p className="text-[10.5px] text-muted-foreground">
                {strings.publish.command}
              </p>
              <p className="mt-1 break-all font-mono text-[11.5px] leading-relaxed">
                {info.data?.buildCommand ?? "—"}
              </p>
            </div>

            {["capacitor", "expo", "react-native", "flutter"].includes(
              info.data?.kind ?? "",
            ) ? (
              <p className="text-[11.5px] leading-relaxed text-muted-foreground">
                {strings.publish.mobileHint}
              </p>
            ) : null}

            {info.data?.version &&
            version.trim() &&
            info.data.version !== version.trim().replace(/^v/i, "") ? (
              <p className="text-[11.5px] leading-relaxed text-warning">
                {strings.publish.versionMismatch
                  .replace("{project}", info.data.version)
                  .replace("{publish}", version.trim())}
              </p>
            ) : null}

            {info.data && !canBuild ? (
              <p className="text-[11.5px] leading-relaxed text-destructive">
                {strings.publish.noCommand}
              </p>
            ) : null}
          </aside>
        </div>
      )}
    </section>
  );
}
