import {
  Suspense,
  lazy,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  CircleCheckIcon,
  CloudUploadIcon,
  FolderArchiveIcon,
  GlobeIcon,
  HammerIcon,
  PackageIcon,
  PlayIcon,
  RefreshCwIcon,
  SquareIcon,
} from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Disclosure } from "@/components/ui/disclosure";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { GithubLogo, ProviderIcon } from "@/components/brand-icon";
import { ErrorState, LoadingState } from "@/components/state";
import { TaskProgress } from "@/components/task-progress";
import { api, toAppError } from "@/lib/api";
import { notifyOpenError } from "@/lib/notify";
import type {
  BuildResult,
  OperationKind,
  Project,
  ProviderDeployResult,
  ProviderId,
  PublishedRelease,
  ReleasePreview,
  UpdateSimulation,
} from "@/lib/bindings";
import { fileName, formatDateTime, providerLabels } from "@/lib/format";
import { strings } from "@/lib/strings";
import { bumpVersion, cleanVersion, isVersionNewer } from "@/lib/version";
import { cn } from "@/lib/utils";

import { useAfterPaint } from "@/lib/use-after-paint";

import { EnvironmentBadge, EnvironmentDisclosure } from "./EnvironmentSection";
import { useDevStatus, useLastVersion, usePublishInfo } from "./hooks";
import { usePreviewStore } from "./preview-store";
import { WebCheckpoints } from "./WebCheckpoints";

// Dependencias y herramientas web se montan tras el primer pintado y en su
// propio chunk: no retrasan el arranque ni ejecutan consultas al abrir.
const DependenciesPanel = lazy(() =>
  import("./DependenciesPanel").then((module) => ({
    default: module.DependenciesPanel,
  })),
);
const WebDeployHistory = lazy(() =>
  import("./WebTools").then((module) => ({
    default: module.WebDeployHistory,
  })),
);
const WebPreflight = lazy(() =>
  import("./WebTools").then((module) => ({ default: module.WebPreflight })),
);
const WebEnvAudit = lazy(() =>
  import("./WebTools").then((module) => ({ default: module.WebEnvAudit })),
);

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

function formatSize(size?: number | null) {
  if (size == null) return null;
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${Math.round(size / 1024)} KB`;
  return `${(size / (1024 * 1024)).toFixed(1)} MB`;
}

export function PublishPanel({ project }: { project: Project }) {
  const queryClient = useQueryClient();
  const info = usePublishInfo(project.id);
  const last = useLastVersion(project.id);
  const dev = useDevStatus(project.id);
  const afterPaint = useAfterPaint();
  const initialized = useRef(false);

  const [version, setVersion] = useState("");
  const [buildResult, setBuildResult] = useState<BuildResult | null>(null);
  const [release, setRelease] = useState<PublishedRelease | null>(null);
  const [deployResult, setDeployResult] =
    useState<ProviderDeployResult | null>(null);
  const [signingKey, setSigningKey] = useState("");
  const [signingPassword, setSigningPassword] = useState("");
  const [simulation, setSimulation] = useState<UpdateSimulation | null>(null);
  const [lastBuiltVersion, setLastBuiltVersion] = useState<string | null>(null);
  const [publishedTag, setPublishedTag] = useState<string | null>(null);
  const [pendingBuild, setPendingBuild] = useState<{
    target: string;
    publishAfter: boolean;
  } | null>(null);
  const [pendingPublish, setPendingPublish] = useState<ReleasePreview | null>(
    null,
  );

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

  const applyBuildResult = (result: BuildResult, target: string): boolean => {
    setBuildResult(result);
    if (!result.success) {
      toast.error(strings.publish.buildFailed);
      return false;
    }
    const built = cleanVersion(target) ?? cleanVersion(info.data?.version);
    if (built) {
      setLastBuiltVersion(built);
      const next = bumpVersion(built, "patch");
      if (next) {
        setVersion((current) =>
          cleanVersion(current) === built ? next : current,
        );
      }
    }
    toast.success(`${strings.publish.buildOk}${built ? ` v${built}` : ""}`);
    void queryClient.invalidateQueries({
      queryKey: ["publish", project.id],
    });
    void queryClient.invalidateQueries({
      queryKey: ["git", project.id],
    });
    return true;
  };

  const build = useMutation({
    mutationFn: (target: string) =>
      api.publishBuild(project.id, target.trim() || undefined),
    meta: { silent: true },
    onSuccess: (result, target) => {
      applyBuildResult(result, target);
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  // One-flow button: build first and, only when it succeeds, prepare the
  // release preview so the usual publish confirmation opens automatically.
  const buildAndPublish = useMutation({
    mutationFn: async (target: string) => {
      const result = await api.publishBuild(
        project.id,
        target.trim() || undefined,
      );
      if (!result.success) {
        return {
          result,
          preview: null as ReleasePreview | null,
          previewError: null as string | null,
        };
      }
      const built =
        cleanVersion(target) ??
        cleanVersion(info.data?.version) ??
        cleanVersion(result.artifactsDir?.split(/[\\/]/).pop());
      if (!built) {
        return {
          result,
          preview: null as ReleasePreview | null,
          previewError: null as string | null,
        };
      }
      const prefix = (last.data?.version ?? publishedTag ?? "").startsWith("v")
        ? "v"
        : "";
      try {
        const preview = await api.publishReleasePreview(
          project.id,
          `${prefix}${built}`,
        );
        return { result, preview: preview as ReleasePreview | null, previewError: null as string | null };
      } catch (error) {
        return {
          result,
          preview: null as ReleasePreview | null,
          previewError: toAppError(error).message,
        };
      }
    },
    meta: { silent: true },
    onSuccess: ({ result, preview, previewError }, target) => {
      if (!applyBuildResult(result, target)) return;
      if (preview) {
        setPendingPublish(preview);
      } else if (previewError) {
        toast.error(previewError);
      }
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const devStart = useMutation({
    mutationFn: () => api.publishDevRun(project.id),
    meta: { silent: true },
    onSuccess: (status) => {
      queryClient.setQueryData(["publish", project.id, "dev"], status);
      toast.success(strings.publish.devStarted);
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const devStop = useMutation({
    mutationFn: () => api.publishDevStop(project.id),
    meta: { silent: true },
    onSuccess: () => {
      queryClient.setQueryData(["publish", project.id, "dev"], {
        running: false,
        pid: null,
        logPath: null,
      });
      usePreviewStore.getState().close();
      toast.success(strings.publish.devStopped);
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const webPreview = useMutation({
    mutationFn: () => api.publishWebPreview(project.id),
    meta: { silent: true },
    onSuccess: (preview) => {
      usePreviewStore.getState().open(project.id, preview.url);
      void dev.refetch();
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const cancel = useMutation({
    mutationFn: (kind: OperationKind) => api.cancelOperation(project.id, kind),
    meta: { silent: true },
    onSuccess: (canceled) => {
      if (!canceled) toast.info(strings.publish.operationFinished);
    },
    onError: (error) => toast.error(toAppError(error).message),
  });

  const publishRelease = useMutation({
    mutationFn: (tag: string) => api.publishRelease(project.id, tag),
    meta: { silent: true },
    onSuccess: (created) => {
      setRelease(created);
      setPublishedTag(created.release.tag);
      toast.success(
        created.uploaded.length > 0
          ? `${strings.publish.released} · ${created.uploaded.length} archivos subidos`
          : strings.publish.released,
      );
    },
    onSettled: () => {
      void queryClient.invalidateQueries({
        queryKey: ["publish", project.id],
      });
      void queryClient.invalidateQueries({ queryKey: ["github"] });
      void queryClient.invalidateQueries({
        queryKey: ["git", project.id],
      });
    },
    onError: (error) => {
      const parsed = toAppError(error);
      if (parsed.code === "OPERATION_CANCELED") toast.info(strings.publish.uploadCanceled);
      else toast.error(parsed.message);
    },
  });

  const previewRelease = useMutation({
    mutationFn: (tag: string) => api.publishReleasePreview(project.id, tag),
    meta: { silent: true },
    onSuccess: (preview) => setPendingPublish(preview),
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
    meta: { silent: true },
    onMutate: () => setDeployResult(null),
    onSuccess: (result) => {
      setDeployResult(result);
      if (result.triggered) {
        toast.success(result.message);
      } else {
        toast.info(result.message);
        if (result.url) void openUrl(result.url);
      }
    },
    onSettled: () => {
      void queryClient.invalidateQueries({
        queryKey: ["providers", "deploys", project.id],
      });
      void queryClient.invalidateQueries({
        queryKey: ["providers", "history", project.id],
      });
    },
    onError: (error) => {
      const parsed = toAppError(error);
      if (parsed.code === "OPERATION_CANCELED") toast.info(strings.publish.deployRequestCanceled);
      else toast.error(parsed.message);
    },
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
  const publishedVersion = isVersionNewer(publishedTag, last.data?.version)
    ? publishedTag
    : (last.data?.version ?? publishedTag ?? null);
  const compiledVersion =
    lastBuiltVersion ?? info.data?.lastCompiledVersion ?? null;
  const compiledIsInfo =
    cleanVersion(compiledVersion) ===
    cleanVersion(info.data?.lastCompiledVersion);
  const hasGithub = Boolean(project.githubOwner && project.githubRepo);
  const canPublish = hasGithub && isVersionNewer(compiledVersion, publishedVersion);
  const compiledPendingPublish = isVersionNewer(compiledVersion, publishedVersion);
  const suggestionBase = compiledPendingPublish
    ? compiledVersion
    : publishedVersion;
  const publishedUrl =
    release && cleanVersion(release.release.tag) === cleanVersion(publishedVersion)
      ? release.release.url
      : (last.data?.url ?? null);
  const compiledDir = compiledIsInfo ? info.data?.lastCompiledDir : null;
  const tagPrefix = (last.data?.version ?? publishedTag ?? "").startsWith("v")
    ? "v"
    : "";
  const publishTag = compiledVersion
    ? `${tagPrefix}${cleanVersion(compiledVersion) ?? ""}`
    : "";
  const publishingTag = publishRelease.variables ?? publishTag;
  const buildTarget = pendingBuild?.target.trim() ?? "";
  const buildPublishesAfter = pendingBuild?.publishAfter ?? false;
  const buildVersion = cleanVersion(buildTarget);
  const buildIsAlreadyCompiled = Boolean(
    buildVersion && buildVersion === cleanVersion(compiledVersion),
  );
  const suggestedAfterBuild = buildVersion
    ? bumpVersion(buildVersion, "patch")
    : null;
  const versionLabel = version.trim() ? ` v${version.trim()}` : "";
  const buildLabel = build.variables
    ? ` v${cleanVersion(build.variables) ?? build.variables}`
    : versionLabel;
  const combinedLabel = buildAndPublish.variables
    ? ` v${cleanVersion(buildAndPublish.variables) ?? buildAndPublish.variables}`
    : versionLabel;
  const busy =
    cancel.isPending ||
    build.isPending ||
    buildAndPublish.isPending ||
    publishRelease.isPending ||
    previewRelease.isPending;
  const canBuild = Boolean(info.data?.buildCommand);
  const signingRequired = Boolean(info.data?.requiresSigning);
  // Only desktop shells can be launched and tested in place; web previews use
  // "Ver web" and mobile targets need a device/emulator.
  const canTestApp =
    Boolean(info.data?.devCommand) &&
    ["tauri", "electron"].includes(info.data?.kind ?? "");

  const devButton = canTestApp ? (
    dev.data?.running ? (
      <Button
        size="lg"
        variant="outline"
        className="w-32 justify-center"
        onClick={() => devStop.mutate()}
        disabled={devStop.isPending}
      >
        <SquareIcon aria-hidden="true" />
        {strings.publish.stopTest}
      </Button>
    ) : (
      <Button
        size="lg"
        variant="outline"
        className="w-32 justify-center"
        title={info.data?.devCommand ?? undefined}
        onClick={() => devStart.mutate()}
        disabled={devStart.isPending}
      >
        <PlayIcon aria-hidden="true" />
        {devStart.isPending
          ? strings.publish.testStarting
          : strings.publish.testApp}
      </Button>
    )
  ) : null;

  const devNote = dev.data?.running ? (
    <p className="animate-enter flex flex-wrap items-center gap-x-2 gap-y-1 rounded-lg border border-border bg-card px-3 py-2 text-xs text-muted-foreground">
      <span className="font-medium text-foreground">
        {strings.publish.devRunning}
      </span>
      {dev.data.pid ? <span>· PID {dev.data.pid}</span> : null}
      {dev.data.logPath ? (
        <span>
          ·{" "}
          <InlineLink
            onClick={() =>
              void api
                .openProjectPath(project.id, dev.data.logPath as string)
                .catch(notifyOpenError)
            }
          >
            {strings.publish.viewLog}
          </InlineLink>
        </span>
      ) : null}
    </p>
  ) : null;

  const actions = (
    <div className="space-y-3">
      <div className="flex flex-wrap gap-2">
        <Button
          size="lg"
          variant={hasGithub ? "outline" : "default"}
          onClick={() =>
            setPendingBuild({ target: version.trim(), publishAfter: false })
          }
          disabled={busy || !canBuild}
        >
          <HammerIcon aria-hidden="true" />
          {`${strings.publish.build}${versionLabel}`}
        </Button>

        {hasGithub ? (
          <Button
            size="lg"
            onClick={() =>
              setPendingBuild({ target: version.trim(), publishAfter: true })
            }
            disabled={busy || !canBuild}
          >
            <CloudUploadIcon aria-hidden="true" />
            {`${strings.publish.buildAndPublish}${versionLabel}`}
          </Button>
        ) : null}

        {devButton ? <div className="ml-auto">{devButton}</div> : null}
      </div>

      {devNote}

      {canPublish ? (
        <div className="animate-enter flex flex-wrap items-center justify-between gap-2 rounded-lg border border-success/30 bg-success/8 px-3 py-2.5">
          <p className="flex items-center gap-2 text-xs font-medium">
            <CircleCheckIcon aria-hidden="true" className="size-4 text-success" />
            v{cleanVersion(compiledVersion)} lista para publicar
          </p>
          <Button
            variant="outline"
            size="sm"
            onClick={() => previewRelease.mutate(publishTag)}
            disabled={busy}
          >
            <GithubLogo />
            {`${strings.publish.release} ${publishTag}`}
          </Button>
        </div>
      ) : null}

      {build.isPending || buildAndPublish.isPending ? (
        <TaskProgress
          label={`${strings.publish.compiling}${build.isPending ? buildLabel : combinedLabel}…`}
          detail={info.data?.buildCommand}
        />
      ) : null}
      {previewRelease.isPending ? (
        <TaskProgress label={strings.publish.preparingFiles} />
      ) : null}
      {publishRelease.isPending ? (
        <TaskProgress
          label={`${strings.publish.publishing} ${publishingTag}`}
          cancel={{
            label: cancel.isPending ? strings.publish.canceling : strings.publish.cancelUpload,
            onClick: () => cancel.mutate("uploadRelease"),
            pending: cancel.isPending,
          }}
        />
      ) : null}
    </div>
  );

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
      <div className="flex flex-wrap items-center gap-3">
        <h2 className="font-heading text-[30px] leading-none">
          {isWeb ? strings.publish.deployTitle : strings.publish.title}
        </h2>
        <EnvironmentBadge env={info.data?.environment} />
      </div>

      <dl className={cn("mt-4 grid overflow-hidden rounded-xl border border-border bg-card", !isWeb && "sm:grid-cols-2")}>
        <div className="px-4 py-3">
          <dt className="flex items-center gap-2 text-xs font-medium text-muted-foreground">
            <CloudUploadIcon aria-hidden="true" className="size-3.5" />
            {strings.publish.lastPublished}
          </dt>
          <dd className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1">
            <span className="font-mono text-lg font-medium tabular-nums">
              {last.isFetching && !publishedVersion ? "…" : (publishedVersion ?? "—")}
            </span>
            {publishedUrl ? (
              <span className="text-xs">
                <InlineLink onClick={() => void openUrl(publishedUrl)}>
                  {strings.publish.view}
                </InlineLink>
              </span>
            ) : null}
            <Button
              size="icon-xs"
              variant="ghost"
              className="ml-auto text-muted-foreground hover:text-foreground"
              onClick={() => void last.refetch()}
              disabled={last.isFetching}
              aria-label="Actualizar versi?n publicada"
              title="Actualizar versi?n publicada"
            >
              <RefreshCwIcon className={last.isFetching ? "animate-spin" : undefined} />
            </Button>
          </dd>
        </div>

        {!isWeb ? (
          <div className="border-t border-border px-4 py-3 sm:border-l sm:border-t-0">
            <dt className="flex items-center gap-2 text-xs font-medium text-muted-foreground">
              <PackageIcon aria-hidden="true" className="size-3.5" />
              {strings.publish.lastCompiled}
            </dt>
            <dd className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1">
              <span className="font-mono text-lg font-medium tabular-nums">
                {compiledVersion ?? "—"}
              </span>
              {compiledIsInfo && info.data?.lastCompiledAt ? (
                <span className="text-xs text-muted-foreground">
                  {formatDateTime(info.data.lastCompiledAt)}
                </span>
              ) : null}
              {compiledDir ? (
                <span className="text-xs">
                  <InlineLink onClick={() => void api.openProjectPath(project.id, compiledDir).catch(notifyOpenError)}>
                    {strings.publish.openFolder}
                  </InlineLink>
                </span>
              ) : null}
            </dd>
          </div>
        ) : null}
      </dl>

      {isWeb ? (
        <div className="mt-4 space-y-3">
          <div className="flex flex-wrap items-center gap-2">
            <WebCheckpoints projectId={project.id} />
            {devButton}
            {info.data?.devUrl ? (
              <Button
                size="lg"
                onClick={() => webPreview.mutate()}
                disabled={webPreview.isPending}
                title={info.data.devUrl}
              >
                <GlobeIcon aria-hidden="true" />
                {webPreview.isPending
                  ? strings.publish.openingWeb
                  : strings.publish.openWeb}
              </Button>
            ) : null}
            {info.data?.webProviders.map((providerId) => (
              <Button
                key={providerId}
                size="lg"
                className="gap-2"
                onClick={() => deploy.mutate(providerId)}
                disabled={deploy.isPending || cancel.isPending}
              >
                <ProviderIcon provider={providerId} className="size-3.5" />
                {strings.publish.deployIn} {providerLabels[providerId]}
              </Button>
            ))}
          </div>

          {devNote}

          {webPreview.isPending ? (
            <TaskProgress
              label={strings.publish.openingWeb}
              detail={info.data?.devUrl}
            />
          ) : null}

          {info.data && info.data.webProviders.length === 0 ? (
            <p className="text-[12.5px] text-muted-foreground">
              {strings.publish.noWebProvider}
            </p>
          ) : null}

          {info.data?.webProviders.includes("vercel") ? (
            <p className="break-all text-xs text-muted-foreground" title={project.path}>
              {strings.publish.vercelSource} <span className="font-mono">{project.path}</span>
            </p>
          ) : null}

          {deploy.isPending ? (
            <TaskProgress
              label={`${strings.publish.deploying} ${
                deploy.variables ? providerLabels[deploy.variables] : ""
              }`.trim()}
              cancel={{
                label: cancel.isPending ? strings.publish.canceling : strings.publish.cancelDeploy,
                onClick: () => cancel.mutate("triggerDeploy"),
                pending: cancel.isPending,
              }}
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

          <div className="space-y-3 border-t border-border/60 pt-3">
            {afterPaint ? (
              <Suspense fallback={null}>
                <WebDeployHistory projectId={project.id} watchUntil={deploy.submittedAt + 45_000} />
                <WebPreflight projectId={project.id} />
                <WebEnvAudit projectId={project.id} />
              </Suspense>
            ) : null}
          </div>
        </div>
      ) : (
        <div className="mt-4 space-y-3">
          <section
            className="space-y-3.5 rounded-xl border border-border bg-card p-4"
            aria-label={strings.publish.version}
          >
            <div className="flex flex-wrap items-end gap-x-4 gap-y-3">
              <div className="space-y-1.5">
                <Label htmlFor="publish-version" className="text-xs font-medium">
                  {strings.publish.version}
                </Label>
                <Input
                  id="publish-version"
                  className="h-10 w-32 bg-background/55 font-mono text-base tabular-nums"
                  value={version}
                  placeholder="1.0.0"
                  onChange={(event) => setVersion(event.target.value)}
                />
              </div>
              {suggestionBase ? (
                <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
                  <span className="text-muted-foreground">
                    {strings.publish.suggest}
                  </span>
                  {(["patch", "minor", "major"] as const).map((kind) => {
                    const suggested = bumpVersion(suggestionBase, kind);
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
            </div>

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

            {actions}
          </section>

          {buildResult ? (
            <div
              role={buildResult.success ? "status" : "alert"}
              className="animate-enter space-y-1.5 rounded-lg border border-border bg-card p-3"
            >
              <p
                className={cn(
                  "text-[13px] font-medium",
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
                      void api.openProjectPath(
                        project.id,
                        buildResult.artifactsDir as string,
                      ).catch(notifyOpenError)
                    }
                  >
                    {strings.publish.openFolder}
                  </InlineLink>
                </p>
              ) : null}
            </div>
          ) : null}

          {release ? (
            <div role="status" className="animate-enter space-y-1 rounded-lg border border-border bg-card p-3 text-[13px]">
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

          <Disclosure
            title={strings.publish.compiledHistory}
            icon={FolderArchiveIcon}
            summary={`${info.data?.compiledVersions.length ?? 0}`}
            className="bg-card"
          >
            {info.data?.compiledVersions.length ? (
              <div className="space-y-2">
                <p className="text-[11px] leading-relaxed text-muted-foreground">
                  {strings.publish.compiledHistoryHint}
                </p>
                <ul className="divide-y divide-border/60 rounded-lg border border-border/70">
                  {info.data.compiledVersions.map((build) => {
                    const clean = cleanVersion(build.version) ?? build.version;
                    const tag = `${tagPrefix}${clean}`;
                    return (
                      <li
                        key={build.dir}
                        className="flex flex-wrap items-center gap-2.5 px-3 py-2.5"
                      >
                        <div className="min-w-32 flex-1">
                          <p className="font-mono text-[12.5px] tabular-nums">
                            v{clean}
                            {build.builtAt ? (
                              <span className="ml-2 font-sans text-[11px] text-muted-foreground">
                                {formatDateTime(build.builtAt)}
                              </span>
                            ) : null}
                          </p>
                          <p
                            className="truncate text-[11px] text-muted-foreground"
                            title={build.artifacts.join(", ")}
                          >
                            {build.artifacts.join(", ") || "—"}
                          </p>
                        </div>
                        <Button
                          size="sm"
                          variant="outline"
                          onClick={() =>
                            void api.openProjectPath(project.id, build.dir).catch(notifyOpenError)
                          }
                        >
                          {strings.publish.openFolder}
                        </Button>
                        {hasGithub ? (
                          <Button
                            size="sm"
                            aria-label={`${strings.publish.publishShort} v${clean}`}
                            onClick={() => previewRelease.mutate(tag)}
                            disabled={busy}
                          >
                            {previewRelease.isPending &&
                            previewRelease.variables === tag
                              ? strings.publish.preparingFiles
                              : strings.publish.publishShort}
                          </Button>
                        ) : null}
                      </li>
                    );
                  })}
                </ul>
              </div>
            ) : (
              <p className="text-xs text-muted-foreground">
                {strings.publish.compiledHistoryEmpty}
              </p>
            )}
          </Disclosure>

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

          <Disclosure title={strings.publish.details}>
            <div className="space-y-2.5">
              <div>
                <p className="text-[10.5px] text-muted-foreground">
                  {strings.publish.command}
                </p>
                <p className="mt-0.5 break-all font-mono text-[11px] leading-relaxed">
                  {info.data?.buildCommand ?? "—"}
                </p>
              </div>

              {info.data?.kind === "tauri" ? (
                <div className="flex justify-end">
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() => simulateUpdate.mutate()}
                    disabled={
                      simulateUpdate.isPending ||
                      build.isPending ||
                      buildAndPublish.isPending ||
                      publishRelease.isPending
                    }
                  >
                    {simulateUpdate.isPending
                      ? strings.publish.simulating
                      : strings.publish.simulate}
                  </Button>
                </div>
              ) : null}

              {["capacitor", "expo", "react-native", "flutter"].includes(
                info.data?.kind ?? "",
              ) ? (
                <p className="text-[11px] leading-relaxed text-muted-foreground">
                  {strings.publish.mobileHint}
                </p>
              ) : null}
            </div>
          </Disclosure>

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

      <EnvironmentDisclosure
        projectId={project.id}
        env={info.data?.environment}
        dev={dev.data}
      />
      {afterPaint ? (
        <Suspense fallback={null}>
          <DependenciesPanel projectId={project.id} busy={busy || deploy.isPending || Boolean(dev.data?.running)} />
        </Suspense>
      ) : null}

      <Dialog
        open={pendingBuild !== null}
        onOpenChange={(open) => {
          if (!open) setPendingBuild(null);
        }}
      >
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>
              {buildPublishesAfter
                ? buildVersion
                  ? strings.publish.confirmBuildAndPublishTitle.replace(
                      "{version}",
                      buildVersion,
                    )
                  : strings.publish.buildAndPublish
                : buildVersion
                  ? strings.publish.confirmBuildTitle.replace(
                      "{version}",
                      buildVersion,
                    )
                  : "Compilar"}
            </DialogTitle>
          </DialogHeader>

          <div className="space-y-3 text-[13px]">
            <p className="leading-relaxed text-muted-foreground">
              {buildPublishesAfter
                ? buildVersion
                  ? strings.publish.confirmBuildAndPublishBody.replace(
                      "{version}",
                      buildVersion,
                    )
                  : strings.publish.confirmBuildAndPublishCurrentBody
                : buildVersion
                  ? strings.publish.confirmBuildBody.replace(
                      "{version}",
                      buildVersion,
                    )
                  : strings.publish.confirmBuildCurrentBody}
            </p>

            <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1.5">
              <dt className="text-muted-foreground">
                {strings.publish.currentVersion}
              </dt>
              <dd className="font-mono">{info.data?.version ?? "—"}</dd>
              {buildVersion ? (
                <>
                  <dt className="text-muted-foreground">
                    {strings.publish.targetVersion}
                  </dt>
                  <dd className="font-mono">v{buildVersion}</dd>
                </>
              ) : null}
            </dl>

            {buildIsAlreadyCompiled && buildVersion ? (
              <div className="space-y-2 rounded-lg border border-warning/30 bg-warning/10 px-3 py-2.5">
                <p className="text-[12px] leading-relaxed text-warning">
                  {(compiledPendingPublish
                    ? strings.publish.alreadyCompiledPending
                    : strings.publish.alreadyCompiledPublished
                  ).replace("{version}", buildVersion)}
                </p>
                {suggestedAfterBuild ? (
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() => {
                      setVersion(suggestedAfterBuild);
                      setPendingBuild({
                        target: suggestedAfterBuild,
                        publishAfter: buildPublishesAfter,
                      });
                    }}
                  >
                    {strings.publish.useSuggestedVersion.replace(
                      "{version}",
                      suggestedAfterBuild,
                    )}
                  </Button>
                ) : null}
              </div>
            ) : null}
          </div>

          <DialogFooter>
            <Button
              variant="ghost"
              onClick={() => setPendingBuild(null)}
            >
              {strings.common.cancel}
            </Button>
            <Button
              onClick={() => {
                const target = buildTarget;
                const publishAfter = buildPublishesAfter;
                setPendingBuild(null);
                if (publishAfter) {
                  buildAndPublish.mutate(target);
                } else {
                  build.mutate(target);
                }
              }}
              disabled={build.isPending || buildAndPublish.isPending}
            >
              {buildPublishesAfter
                ? strings.publish.confirmBuildAndPublishAction
                : strings.publish.confirmBuildAction}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog
        open={pendingPublish !== null}
        onOpenChange={(open) => {
          if (!open) setPendingPublish(null);
        }}
      >
        <DialogContent className="sm:max-w-lg">
          <DialogHeader>
            <DialogTitle>
              {pendingPublish
                ? `${strings.publish.confirmPublishTitle} ${pendingPublish.tag}`
                : strings.publish.confirmPublishTitle}
            </DialogTitle>
          </DialogHeader>

          <div className="space-y-2.5 text-[13px]">
            <p className="leading-relaxed text-muted-foreground">
              {strings.publish.confirmPublishBody.replace(
                "{tag}",
                pendingPublish?.tag ?? "",
              )}
            </p>

            <p className="text-[11.5px] leading-relaxed text-muted-foreground">
              {pendingPublish &&
              cleanVersion(compiledVersion) &&
              cleanVersion(pendingPublish.tag) !== cleanVersion(compiledVersion)
                ? strings.publish.confirmPublishRepublish
                : strings.publish.confirmPublishCommit}
            </p>

            {pendingPublish?.files.length ? (
              <ul className="max-h-64 space-y-1.5 overflow-auto rounded-lg border border-border/70 p-3">
                {pendingPublish.files.map((file) => (
                  <li
                    key={file.name}
                    className="flex items-center justify-between gap-3"
                  >
                    <span className="min-w-0 truncate font-mono text-[11.5px]">
                      {file.name}
                    </span>
                    <span className="shrink-0 text-[10.5px] text-muted-foreground">
                      {file.generated
                        ? strings.publish.generatedOnUpload
                        : formatSize(file.size)}
                    </span>
                  </li>
                ))}
              </ul>
            ) : (
              <p className="text-[12px] leading-relaxed text-warning">
                {strings.publish.confirmPublishEmpty}
              </p>
            )}
          </div>

          <DialogFooter>
            <Button
              variant="ghost"
              onClick={() => setPendingPublish(null)}
            >
              {strings.common.cancel}
            </Button>
            <Button
              onClick={() => {
                const tag = pendingPublish?.tag;
                setPendingPublish(null);
                if (tag) publishRelease.mutate(tag);
              }}
              disabled={publishRelease.isPending}
            >
              {strings.publish.confirmPublishAction}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </section>
  );
}
