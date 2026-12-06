import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { GitBranchIcon } from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, toAppError } from "@/lib/api";
import type { GithubConnection } from "@/lib/bindings";
import { GITHUB_TOKEN_URL } from "@/lib/format";
import { strings } from "@/lib/strings";
import { ProviderSettings } from "@/features/deploys/ProviderSettings";

type SettingsPageProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  connection: GithubConnection | null;
  onChanged: () => void;
};

export function SettingsPage({
  open,
  onOpenChange,
  connection,
  onChanged,
}: SettingsPageProps) {
  const [token, setToken] = useState("");
  const [pending, setPending] = useState(false);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const cli = useQuery({
    queryKey: ["github", "cli"],
    queryFn: api.githubDetectCli,
    staleTime: 60_000,
  });

  async function importFromCli() {
    setImporting(true);
    setError(null);
    try {
      await api.githubImportCli();
      toast.success(strings.toast.githubConnected);
      onChanged();
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setImporting(false);
    }
  }

  async function connect() {
    if (!token.trim()) {
      setError("El token es obligatorio.");
      return;
    }
    setPending(true);
    setError(null);
    try {
      await api.connectGithub(token.trim());
      setToken("");
      toast.success(strings.toast.githubConnected);
      onChanged();
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setPending(false);
    }
  }

  async function disconnect() {
    setPending(true);
    setError(null);
    try {
      await api.disconnectGithub();
      toast.success(strings.toast.githubDisconnected);
      onChanged();
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setPending(false);
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{strings.settings.title}</DialogTitle>
          <DialogDescription>{strings.settings.description}</DialogDescription>
        </DialogHeader>

        <section className="space-y-3">
          <h3 className="flex items-center gap-2 text-sm font-medium">
            <GitBranchIcon className="size-4" />
            {strings.settings.github}
          </h3>

          {connection ? (
            <div className="space-y-2 rounded-lg border bg-muted/30 p-3 text-sm">
              <p>
                {strings.settings.connectedAs}{" "}
                <strong>{connection.login}</strong>
              </p>
              <div className="space-y-1">
                <p className="text-xs uppercase tracking-wide text-muted-foreground">
                  {strings.settings.owners}
                </p>
                <ul className="flex flex-wrap gap-1.5">
                  {connection.owners.map((owner) => (
                    <li
                      key={owner}
                      className="rounded-full border bg-background px-2 py-0.5 text-xs"
                    >
                      {owner}
                    </li>
                  ))}
                </ul>
              </div>
              <Button
                variant="destructive"
                size="sm"
                onClick={() => void disconnect()}
                disabled={pending}
              >
                {strings.settings.disconnect}
              </Button>
            </div>
          ) : (
            <p className="text-sm text-muted-foreground">
              {strings.settings.noConnection}
            </p>
          )}

          {cli.data ? (
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-dashed p-2 text-xs">
              <span>
                {cli.data.source} · {cli.data.masked}
              </span>
              <Button
                size="xs"
                onClick={() => void importFromCli()}
                disabled={importing}
              >
                {importing
                  ? strings.common.working
                  : strings.settings.useCliToken}
              </Button>
            </div>
          ) : null}

          <div className="space-y-2">
            <Label htmlFor="github-token">{strings.settings.tokenLabel}</Label>
            <Input
              id="github-token"
              type="password"
              autoComplete="off"
              value={token}
              placeholder={strings.settings.tokenPlaceholder}
              onChange={(event) => setToken(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  void connect();
                }
              }}
            />
            <p className="text-xs text-muted-foreground">
              {strings.settings.tokenHelp}{" "}
              <button
                type="button"
                onClick={() => void openUrl(GITHUB_TOKEN_URL)}
                className="underline underline-offset-2 hover:text-foreground"
              >
                {strings.settings.createToken}
              </button>
            </p>
          </div>

          {error ? (
            <p role="alert" className="text-sm text-destructive">
              {error}
            </p>
          ) : null}

          <div className="flex justify-end">
            <Button onClick={() => void connect()} disabled={pending}>
              {pending ? strings.common.working : strings.settings.connect}
            </Button>
          </div>
        </section>

        <div className="border-t pt-3">
          <ProviderSettings />
        </div>
      </DialogContent>
    </Dialog>
  );
}
