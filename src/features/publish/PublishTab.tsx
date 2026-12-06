import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, toAppError } from "@/lib/api";
import type {
  BuildResult,
  Project,
  ProviderDeployResult,
  ProviderId,
  ReleaseInfo,
} from "@/lib/bindings";
import { providerLabels } from "@/lib/format";
import { strings } from "@/lib/strings";

export function PublishTab({ project }: { project: Project }) {
  const queryClient = useQueryClient();
  const info = useQuery({
    queryKey: ["publish", project.id],
    queryFn: () => api.publishInfo(project.id),
    staleTime: 30_000,
  });

  const [version, setVersion] = useState("");
  const [buildResult, setBuildResult] = useState<BuildResult | null>(null);
  const [release, setRelease] = useState<ReleaseInfo | null>(null);
  const [deployResult, setDeployResult] =
    useState<ProviderDeployResult | null>(null);

  useEffect(() => {
    if (info.data?.version) {
      setVersion((current) => current || (info.data?.version as string));
    }
  }, [info.data]);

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
    mutationFn: () => api.publishRelease(project.id, version),
    onSuccess: (created) => {
      setRelease(created);
      toast.success(strings.publish.released);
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

  const versionLabel = version.trim() ? ` v${version.trim()}` : "";

  return (
    <div className="h-full overflow-auto p-6">
      <div className="mx-auto max-w-3xl space-y-4">
        <section className="space-y-3 rounded-lg border p-4">
          <div className="flex flex-wrap items-end gap-3">
            <div className="space-y-1">
              <Label htmlFor="publish-version">{strings.publish.version}</Label>
              <Input
                id="publish-version"
                className="w-40"
                value={version}
                placeholder="1.0.0"
                onChange={(event) => setVersion(event.target.value)}
              />
            </div>
            <div className="min-w-0 flex-1 text-xs text-muted-foreground">
              <p className="truncate">
                {strings.publish.command}:{" "}
                <span className="font-mono">
                  {info.data?.buildCommand ?? "—"}
                </span>
              </p>
              <p>{info.data?.kind ?? ""}</p>
            </div>
            <Button
              onClick={() => build.mutate()}
              disabled={build.isPending || !info.data?.buildCommand}
            >
              {build.isPending
                ? strings.publish.building
                : `${strings.publish.build}${versionLabel}`}
            </Button>
          </div>

          {info.data && !info.data.buildCommand ? (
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
              <pre className="max-h-64 overflow-auto whitespace-pre-wrap rounded-md border bg-muted/30 p-2 font-mono text-xs">
                {buildResult.output || "—"}
              </pre>
            </div>
          ) : null}
        </section>

        {info.data?.isWeb ? (
          <section className="space-y-3 rounded-lg border p-4">
            <div>
              <h3 className="text-sm font-medium">
                {strings.publish.deployTitle}
              </h3>
              <p className="text-xs text-muted-foreground">
                {strings.publish.deployHint}
              </p>
            </div>

            {info.data.webProviders.length === 0 ? (
              <p className="text-sm text-muted-foreground">
                {strings.publish.noWebProvider}
              </p>
            ) : (
              <div className="flex flex-wrap gap-2">
                {info.data.webProviders.map((providerId) => (
                  <Button
                    key={providerId}
                    onClick={() => deploy.mutate(providerId)}
                    disabled={deploy.isPending}
                  >
                    {strings.publish.deployIn}{" "}
                    {providerLabels[providerId]}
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
          </section>
        ) : (
          <section className="space-y-3 rounded-lg border p-4">
            <div>
              <h3 className="text-sm font-medium">
                {strings.publish.releaseTitle}
              </h3>
              <p className="text-xs text-muted-foreground">
                {strings.publish.releaseHint}
              </p>
            </div>
            <Button
              onClick={() => publishRelease.mutate()}
              disabled={publishRelease.isPending || !version.trim()}
            >
              {publishRelease.isPending
                ? strings.publish.releasing
                : `${strings.publish.release}${versionLabel}`}
            </Button>
            {release ? (
              <p className="text-sm">
                {strings.publish.released} ·{" "}
                <button
                  type="button"
                  className="underline underline-offset-2"
                  onClick={() => void openUrl(release.url)}
                >
                  {release.tag}
                </button>
              </p>
            ) : null}
          </section>
        )}
      </div>
    </div>
  );
}
