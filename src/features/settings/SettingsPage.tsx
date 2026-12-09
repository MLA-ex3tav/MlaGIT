import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";

import { GithubLogo } from "@/components/brand-icon";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Disclosure } from "@/components/ui/disclosure";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, toAppError } from "@/lib/api";
import type { GithubConnection } from "@/lib/bindings";
import { GITHUB_TOKEN_URL } from "@/lib/format";
import { strings } from "@/lib/strings";
import { ProviderSettings } from "@/features/deploys/ProviderSettings";
import { GithubOAuthLogin } from "./GithubOAuthLogin";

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

  const tokenForm = (
    <div className="space-y-2.5">
      {cli.data ? (
        <div className="flex flex-wrap items-center justify-between gap-2 text-[11.5px]">
          <span className="font-mono text-muted-foreground">
            {cli.data.source} · {cli.data.masked}
          </span>
          <Button
            size="xs"
            variant="outline"
            onClick={() => void importFromCli()}
            disabled={importing}
          >
            {importing
              ? strings.common.working
              : strings.settings.useCliToken}
          </Button>
        </div>
      ) : null}

      <div className="space-y-1.5">
        <Label
          htmlFor="github-token"
          className="text-[11px] text-muted-foreground"
        >
          {strings.settings.tokenLabel}
        </Label>
        <Input
          id="github-token"
          type="password"
          autoComplete="off"
          className="h-9"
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
        <button
          type="button"
          onClick={() => void openUrl(GITHUB_TOKEN_URL)}
          className="text-[11px] text-muted-foreground underline decoration-border underline-offset-4 hover:text-foreground"
        >
          {strings.settings.createToken}
        </button>
      </div>

      {error ? (
        <p role="alert" className="text-[12.5px] text-destructive">
          {error}
        </p>
      ) : null}

      <div className="flex justify-end">
        <Button onClick={() => void connect()} disabled={pending}>
          {pending ? strings.common.working : strings.settings.connect}
        </Button>
      </div>
    </div>
  );

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{strings.settings.title}</DialogTitle>
        </DialogHeader>

        <section className="space-y-3 border-b border-border/70 pb-4">
          <h3 className="flex items-center gap-2 font-heading text-[18px]">
            <GithubLogo className="size-4" />
            {strings.settings.github}
          </h3>

          {connection ? (
            <>
              <div className="space-y-2.5 rounded-lg border border-border/70 bg-card/40 p-3 text-[13px]">
                <p>
                  {strings.settings.connectedAs}{" "}
                  <strong className="font-medium">{connection.login}</strong>
                </p>
                <ul className="flex flex-wrap gap-1.5">
                  {connection.owners.map((owner) => (
                    <li
                      key={owner}
                      className="rounded border border-border/70 bg-background/60 px-1.5 py-0.5 font-mono text-[10.5px]"
                    >
                      {owner}
                    </li>
                  ))}
                </ul>
                <Button
                  variant="destructive"
                  size="sm"
                  onClick={() => void disconnect()}
                  disabled={pending}
                >
                  {strings.settings.disconnect}
                </Button>
              </div>

              <Disclosure title={strings.settings.changeToken}>
                <div className="space-y-3">
                  <GithubOAuthLogin onChanged={onChanged} />
                  {tokenForm}
                </div>
              </Disclosure>
            </>
          ) : (
            <>
              <p className="text-[13px] text-muted-foreground">
                {strings.settings.noConnection}
              </p>
              <GithubOAuthLogin onChanged={onChanged} />
              <Disclosure title={strings.settings.useToken}>
                {tokenForm}
              </Disclosure>
            </>
          )}
        </section>

        <Disclosure title={strings.providers.title} className="mt-1">
          <ProviderSettings />
        </Disclosure>
      </DialogContent>
    </Dialog>
  );
}
