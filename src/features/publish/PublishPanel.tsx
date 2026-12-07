import { useEffect, useRef, useState, type ReactNode } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openPath, openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Disclosure } from "@/components/ui/disclosure";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ProviderIcon } from "@/components/brand-icon";
import { ErrorState, LoadingState } from "@/components/state";
import { TaskProgress } from "@/components/task-progress";
import { api, toAppError } from "@/lib/api";
import type {
  BuildResult,
  Project,
  ProviderDeployResult,
  ProviderId,
  PublishedRelease,
  UpdateSimulation,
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
  children: ReactNode;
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

function SimRow({
  label,
  value,
  ok,
}: {
  label: string;
  value: string;
  ok?: boolean;
}) {
  return (
    <div className="flex items-center justify-between gap-3">
      <span className="shrink-0 text-muted-foreground">{label}</span>
      <span
        className={cn(
          "min-w-0 truncate font-mono",
          ok === true
            ? "text-success"
            : ok === false
              ? "text-destructive"
              : "text-foreground",
        )}
        title={value}
      >
        {value}
      </span>
    </div>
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
  const [simulation, setSimulation] = useState<UpdateSimulation | null>(null);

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
    mutationFn: () =>
      api.publishBuild(project.id, version.trim() || undefined),
    onSuccess: (result) => {
      setBuildResult(result);
      if (result.success) {
        toast.success(`${strings.publish.buildOk}${versionLabel}`);
        void queryClient.invalidateQueries({
          queryKey: ["publish", project.id],
        });
      } else {
        toast.error(strings.publish.buildFailed);
      }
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

  const simulateUpdate = useMutation({
    mutationFn: () => api.publishSimulateUpdate(project.id),
    onSuccess: (result) => {
      setSimulation(result);
      if (!result.reachable) {
        toast.error(result.error ?? strings.publish.simulateFailed);
      } else if (!result.keyMatches || !result.signatureValid) {
        toast.error(strings.publish.simulateSignatureFailed);
      } else if (!result.updateAvailable) {
        toast.info(strings.publish.simulateUpToDate);
      } else {
        toast.success(strings.publish.simulateOk);
      }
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
  const signingRequired = Boolean(info.data?.requiresSigning);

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
    <section className="border-b border-border/70 pb-6">
      <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
        <h2 className="font-heading text-[28px] leading-none">
          {isWeb ? strings.publish.deployTitle : strings.publish.title}
        </h2>
        {last.data?.version ? (
          <p className="flex items-center gap-1.5 text-[11px] text-muted-foreground">
            <span>{strings.publish.lastPublished}</span>
            <span className="font-mono tabular-nums text-foreground">
              {last.data.version}
            </span>
            {last.data.url ? (
              <InlineLink
                onClick={() => void openUrl(last.data?.url as string)}
              >
                {strings.publish.view}
              </InlineLink>
            ) : null}
          </p>
        ) : null}
      </div>

      {isWeb ? (
        <div className="mt-4 space-y-3">
          {info.data && info.data.webProviders.length === 0 ? (
            <p className="text-[12.5px] text-muted-foreground">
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

          {deploy.isPending ? (
            <TaskProgress
              label={`${strings.publish.deploying} ${
                deploy.variables ? providerLabels[deploy.variables] : ""
              }`.trim()}
            />
          ) : null}

          {deployResult ? (
            <p className="text-[12.5px]">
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
        <div className="mt-4 space-y-3">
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
              disabled={build.isPending || publishRelease.isPending || !canBuild}
            >
              {build.isPending
                ? strings.publish.building
                : `${strings.publish.build}${versionLabel}`}
            </Button>
            <Button
              size="lg"
              onClick={() => publishRelease.mutate()}
              disabled={
                publishRelease.isPending || build.isPending || !version.trim()
              }
            >
              {publishRelease.isPending
                ? strings.publish.releasing
                : `${strings.publish.release} ${releaseTag}`}
            </Button>
            {info.data?.kind === "tauri" ? (
              <Button
                size="lg"
                variant="outline"
                onClick={() => simulateUpdate.mutate()}
                disabled={
                  simulateUpdate.isPending ||
                  build.isPending ||
                  publishRelease.isPending
                }
              >
                {simulateUpdate.isPending
                  ? strings.publish.simulating
                  : strings.publish.simulate}
              </Button>
            ) : null}
          </div>

          {build.isPending ? (
            <TaskProgress
              label={`${strings.publish.compiling}${versionLabel}`}
              detail={info.data?.buildCommand}
            />
          ) : null}

          {publishRelease.isPending ? (
            <TaskProgress
              label={`${strings.publish.publishing} ${releaseTag}`}
            />
          ) : null}

          {last.data?.version ? (
            <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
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

          {info.data?.version &&
          version.trim() &&
          info.data.version !== version.trim().replace(/^v/i, "") ? (
            <p className="text-[11.5px] leading-relaxed text-warning">
              {strings.publish.versionMismatch
                .replace("{project}", info.data.version)
                .replace("{publish}", version.trim())}
            </p>
          ) : null}

          {!canBuild ? (
            <p className="text-[11.5px] leading-relaxed text-destructive">
              {strings.publish.noCommand}
            </p>
          ) : null}

          {signingRequired ? (
            <Disclosure
              title={strings.publish.signingTitle}
              summary={
                info.data?.signingConfigured
                  ? strings.publish.signingReady
                  : strings.publish.signingPending
              }
            >
              <div className="space-y-2.5">
                {info.data?.signingConfigured ? (
                  <div className="flex justify-end">
                    <Button
                      size="xs"
                      variant="outline"
                      onClick={() => clearSigning.mutate()}
                      disabled={clearSigning.isPending}
                    >
                      {strings.publish.removeSigning}
                    </Button>
                  </div>
                ) : (
                  <>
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
                    {info.data?.signingCandidates.length ? (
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
                                  : "shrink-0 text-warning"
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
                          if (
                            window.confirm(strings.publish.generateConfirm)
                          ) {
                            generateSigning.mutate();
                          }
                        }}
                        disabled={generateSigning.isPending}
                      >
                        {generateSigning.isPending
                          ? strings.common.working
                          : strings.publish.generateKey}
                      </Button>
                      <Button
                        size="xs"
                        className="ml-auto"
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
            </Disclosure>
          ) : null}

          <Disclosure
            title={strings.publish.details}
            summary={
              info.data?.lastCompiledVersion
                ? `v${info.data.lastCompiledVersion}`
                : undefined
            }
          >
            <div className="space-y-2.5">
              {info.data?.lastCompiledVersion ? (
                <p className="flex flex-wrap items-center gap-1.5 text-[11.5px] text-muted-foreground">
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

              <div>
                <p className="text-[10.5px] text-muted-foreground">
                  {strings.publish.command}
                </p>
                <p className="mt-0.5 break-all font-mono text-[11px] leading-relaxed">
                  {info.data?.buildCommand ?? "—"}
                </p>
              </div>

              {["capacitor", "expo", "react-native", "flutter"].includes(
                info.data?.kind ?? "",
              ) ? (
                <p className="text-[11px] leading-relaxed text-muted-foreground">
                  {strings.publish.mobileHint}
                </p>
              ) : null}
            </div>
          </Disclosure>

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

          {simulation ? (
            <div className="space-y-1.5 rounded-lg border border-border/70 bg-card/40 p-3.5">
              <p
                className={cn(
                  "text-[13px] font-medium",
                  !simulation.reachable ||
                    !simulation.keyMatches ||
                    !simulation.signatureValid
                    ? "text-destructive"
                    : simulation.updateAvailable
                      ? "text-success"
                      : "text-muted-foreground",
                )}
              >
                {!simulation.reachable
                  ? strings.publish.simulateFailed
                  : !simulation.keyMatches || !simulation.signatureValid
                    ? strings.publish.simulateSignatureFailed
                    : simulation.updateAvailable
                      ? strings.publish.simulateOk
                      : strings.publish.simulateUpToDate}
              </p>
              <div className="space-y-1 text-[11.5px]">
                <SimRow
                  label={strings.publish.simEndpoint}
                  value={simulation.reachable ? "OK" : "—"}
                  ok={simulation.reachable}
                />
                <SimRow
                  label={strings.publish.simInstalled}
                  value={
                    simulation.installedVersion ??
                    simulation.currentVersion ??
                    "—"
                  }
                />
                <SimRow
                  label={strings.publish.simLatest}
                  value={simulation.latestVersion ?? "—"}
                />
                <SimRow
                  label={strings.publish.simUpdate}
                  value={
                    simulation.updateAvailable
                      ? strings.publish.simYes
                      : strings.publish.simNo
                  }
                  ok={simulation.updateAvailable}
                />
                <SimRow
                  label={strings.publish.simAsset}
                  value={
                    simulation.assetUrl
                      ? `${fileName(simulation.assetUrl)}${
                          simulation.assetSize
                            ? ` · ${(simulation.assetSize / 1048576).toFixed(1)} MB`
                            : ""
                        }`
                      : "—"
                  }
                />
                <SimRow
                  label={strings.publish.simKey}
                  value={`${simulation.signatureKeyId ?? "?"} / ${
                    simulation.publicKeyId ?? "?"
                  }`}
                  ok={simulation.keyMatches}
                />
                <SimRow
                  label={strings.publish.simSignature}
                  value={
                    simulation.signatureValid
                      ? strings.publish.simValid
                      : strings.publish.simInvalid
                  }
                  ok={simulation.signatureValid}
                />
              </div>
              {simulation.error ? (
                <p className="text-[11px] text-destructive">
                  {simulation.error}
                </p>
              ) : null}
              {simulation.notes ? (
                <p className="text-[11px] text-muted-foreground">
                  {simulation.notes}
                </p>
              ) : null}
            </div>
          ) : null}
        </div>
      )}
    </section>
  );
}
