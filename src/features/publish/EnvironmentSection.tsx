import { useState } from "react";
import { AlertTriangleIcon, BoxIcon, PlayIcon, TerminalIcon } from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Disclosure } from "@/components/ui/disclosure";
import { api, toAppError } from "@/lib/api";
import type { DevStatus, EnvironmentInfo } from "@/lib/bindings";
import { notifyOpenError } from "@/lib/notify";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

const RUNTIME_LABELS: Record<string, string> = {
  node: "Node",
  flutter: "Flutter",
  rust: "Rust",
};

export function formatEnvironmentLabel(
  env?: EnvironmentInfo | null,
): string | null {
  if (!env || !env.runtime || env.runtime === "unknown") return null;
  const label = RUNTIME_LABELS[env.runtime] ?? env.runtime;
  const version = env.systemVersion ?? env.version;
  const parts = [version ? `${label} ${version}` : label];
  if (env.packageManager) {
    parts.push(env.packageManager);
  }
  return parts.join(" · ");
}

export function EnvironmentBadge({
  env,
}: {
  env?: EnvironmentInfo | null;
}) {
  const label = formatEnvironmentLabel(env);
  if (!label || !env) return null;

  const hasWarning = Boolean(env.manifestError || env.versionMismatch);

  return (
    <span
      className={cn(
        "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 font-mono text-[11px]",
        hasWarning
          ? "border-warning/40 bg-warning/10 text-warning"
          : "border-border bg-card text-muted-foreground",
      )}
      title={env.manifestError ?? env.versionMismatch ?? label}
    >
      {hasWarning ? (
        <AlertTriangleIcon aria-hidden="true" className="size-3 shrink-0" />
      ) : (
        <BoxIcon aria-hidden="true" className="size-3 shrink-0" />
      )}
      <span>{label}</span>
    </span>
  );
}

function EnvRow({
  label,
  value,
  mono,
}: {
  label: string;
  value: string;
  mono?: boolean;
}) {
  return (
    <div className="flex items-baseline justify-between gap-4 border-b border-border/50 py-1.5 text-xs last:border-b-0">
      <dt className="shrink-0 text-muted-foreground">{label}</dt>
      <dd
        className={cn(
          "min-w-0 truncate text-right text-foreground",
          mono && "font-mono text-[11.5px]",
        )}
        title={value}
      >
        {value}
      </dd>
    </div>
  );
}

export function EnvironmentDisclosure({
  projectId,
  env,
  dev,
}: {
  projectId: string;
  env?: EnvironmentInfo | null;
  dev?: DevStatus | null;
}) {
  const [testRunning, setTestRunning] = useState(false);
  if (!env) return null;

  const runTests = async () => {
    setTestRunning(true);
    try {
      const session = await api.envRun(projectId, "test");
      toast.success(strings.publish.envTestsStarted);
      if (session.logPath) {
        await api
          .openProjectPath(projectId, session.logPath)
          .catch(() => undefined);
      }
    } catch (error) {
      toast.error(toAppError(error).message);
    } finally {
      setTestRunning(false);
    }
  };

  const summary =
    formatEnvironmentLabel(env) ??
    (env.source === "manifest"
      ? strings.publish.envSourceManifest
      : strings.publish.envSourceDetected);

  const runtimeLabel = RUNTIME_LABELS[env.runtime] ?? env.runtime;
  const commandEntries: Array<[string, string]> = (
    [
      ["dev", env.commands.dev],
      ["build", env.commands.build],
      ["test", env.commands.test],
    ] as Array<[string, string | null | undefined]>
  ).filter((entry): entry is [string, string] => Boolean(entry[1]));

  const envVars = Object.entries(env.env ?? {}).filter(
    (entry): entry is [string, string] => typeof entry[1] === "string",
  );
  const portLabel = env.autoPort
    ? env.port
      ? `${strings.publish.envPortAuto} (${env.port})`
      : strings.publish.envPortAuto
    : env.port
      ? String(env.port)
      : null;

  return (
    <Disclosure
      title={strings.publish.envTitle}
      icon={BoxIcon}
      summary={summary}
      className="mt-3 bg-card"
    >
      <div className="space-y-3">
        {env.manifestError ? (
          <p
            role="alert"
            className="rounded-md border border-destructive/30 bg-destructive/8 px-2.5 py-2 text-xs text-destructive"
          >
            {env.manifestError}
          </p>
        ) : null}

        {env.versionMismatch ? (
          <p
            role="status"
            className="rounded-md border border-warning/35 bg-warning/10 px-2.5 py-2 text-xs text-warning"
          >
            {env.versionMismatch}
          </p>
        ) : null}

        <dl>
          <EnvRow label={strings.publish.envRuntime} value={runtimeLabel} />
          {env.systemVersion ? (
            <EnvRow
              label={strings.publish.envSystemVersion}
              value={env.systemVersion}
              mono
            />
          ) : null}
          {env.version ? (
            <EnvRow
              label={strings.publish.envVersion}
              value={env.version}
              mono
            />
          ) : null}
          {env.packageManager ? (
            <EnvRow
              label={strings.publish.envPackageManager}
              value={env.packageManager}
              mono
            />
          ) : null}
          {portLabel ? (
            <EnvRow label={strings.publish.envPort} value={portLabel} mono />
          ) : null}
          <EnvRow
            label={strings.publish.envSource}
            value={
              env.source === "manifest"
                ? strings.publish.envSourceManifest
                : strings.publish.envSourceDetected
            }
          />
          {env.manifestPath ? (
            <EnvRow
              label={strings.publish.envManifestPath}
              value={env.manifestPath}
              mono
            />
          ) : null}
        </dl>

        {commandEntries.length > 0 ? (
          <div className="space-y-1.5">
            <p className="flex items-center gap-1.5 text-[11px] font-medium text-muted-foreground">
              <TerminalIcon aria-hidden="true" className="size-3" />
              {strings.publish.envCommands}
            </p>
            <ul className="space-y-1 rounded-md border border-border/60 bg-muted/25 p-2 font-mono text-[11.5px]">
              {commandEntries.map(([name, cmd]) => (
                <li key={name} className="flex items-baseline gap-2">
                  <span className="w-12 shrink-0 text-muted-foreground">
                    {name}
                  </span>
                  <span className="min-w-0 truncate text-foreground" title={cmd}>
                    {cmd}
                  </span>
                </li>
              ))}
            </ul>
            {env.commands.test ? (
              <Button
                size="sm"
                variant="outline"
                onClick={() => void runTests()}
                disabled={testRunning}
                title={env.commands.test}
              >
                <PlayIcon aria-hidden="true" />
                {testRunning ? strings.common.working : strings.publish.envRunTests}
              </Button>
            ) : null}
          </div>
        ) : null}

        {envVars.length > 0 ? (
          <div className="space-y-1.5">
            <p className="text-[11px] font-medium text-muted-foreground">
              {strings.publish.envVariables}
            </p>
            <ul className="space-y-1 rounded-md border border-border/60 bg-muted/25 p-2 font-mono text-[11.5px]">
              {envVars.map(([key, value]) => (
                <li key={key} className="flex items-baseline gap-2">
                  <span className="shrink-0 text-muted-foreground">{key}=</span>
                  <span className="min-w-0 truncate text-foreground" title={value}>
                    {value}
                  </span>
                </li>
              ))}
            </ul>
          </div>
        ) : null}

        {env.manifestPath || dev?.logPath ? (
          <div className="flex flex-wrap gap-2 pt-0.5">
            {env.manifestPath ? (
              <Button
                size="xs"
                variant="outline"
                onClick={() =>
                  void api
                    .openProjectPath(projectId, env.manifestPath as string)
                    .catch(notifyOpenError)
                }
              >
                {strings.publish.envOpenManifest}
              </Button>
            ) : null}
            {dev?.logPath ? (
              <Button
                size="xs"
                variant="outline"
                onClick={() =>
                  void api
                    .openProjectPath(projectId, dev.logPath as string)
                    .catch(notifyOpenError)
                }
              >
                {strings.publish.envOpenLog}
              </Button>
            ) : null}
          </div>
        ) : null}
      </div>
    </Disclosure>
  );
}
