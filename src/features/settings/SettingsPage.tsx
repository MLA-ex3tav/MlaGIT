import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";

import { GithubLogo } from "@/components/brand-icon";
import { Button } from "@/components/ui/button";
import { Tabs } from "@base-ui/react/tabs";
import { ArrowLeftIcon, CloudIcon, KeyRoundIcon, MoonIcon, RefreshCwIcon, SunIcon, SlidersHorizontalIcon } from "lucide-react";
import { useTheme } from "@/lib/theme";
import { VaultSettings } from "./VaultSettings";
import { Disclosure } from "@/components/ui/disclosure";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, toAppError } from "@/lib/api";
import type { GithubConnection } from "@/lib/bindings";
import { GITHUB_TOKEN_URL } from "@/lib/format";
import { strings } from "@/lib/strings";
import { ProviderSettings } from "@/features/deploys/ProviderSettings";
import { UpdaterSection } from "@/features/updater/UpdaterSection";
import { GithubOAuthLogin } from "./GithubOAuthLogin";

type SettingsPageProps = {
  tab: SettingsTab;
  onTabChange: (tab: SettingsTab) => void;
  onBack: () => void;
  connection: GithubConnection | null;
  onChanged: () => void;
};

function GithubSettings({
  connection,
  onChanged,
}: Pick<SettingsPageProps, "connection" | "onChanged">) {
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
    <section className="space-y-4 rounded-xl bg-card p-5">
      <h3 className="flex items-center gap-2 font-heading text-base">
        <GithubLogo className="size-4" />
        {strings.settings.github}
      </h3>

      {connection ? (
        <>
          <div className="space-y-3 text-[13px]">
            <p>
              {strings.settings.connectedAs}{" "}
              <strong className="font-medium">{connection.login}</strong>
            </p>
            <ul className="flex flex-wrap gap-1.5">
              {connection.owners.map((owner) => (
                <li
                  key={owner}
                  className="rounded border border-border/70 bg-muted/40 px-1.5 py-0.5 font-mono text-[10.5px]"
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
  );
}

const sections = [
  ["general", "General", SlidersHorizontalIcon],
  ["providers", "Proveedores", CloudIcon],
  ["vault", "Clave de bóveda", KeyRoundIcon],
  ["updates", "Actualizaciones", RefreshCwIcon],
] as const;

export type SettingsTab = typeof sections[number][0];

export function SettingsPage({ tab, onTabChange, onBack, connection, onChanged }: SettingsPageProps) {
  const { theme, setTheme } = useTheme();
  return (
    <Tabs.Root value={tab} onValueChange={(value) => onTabChange(value as SettingsTab)} className="@container flex h-full flex-col">
      <header className="shrink-0 space-y-4 bg-card/50 px-6 pb-3 pt-5 xl:px-8">
        <div className="flex items-center gap-3">
          <Button variant="ghost" size="icon" aria-label="Volver" title="Volver" onClick={onBack}>
            <ArrowLeftIcon />
          </Button>
          <h2 className="text-2xl">{strings.settings.title}</h2>
        </div>
        <Tabs.List aria-label="Ajustes" className="workspace-tabs max-w-full">
          {sections.map(([id, label, Icon]) => (
            <Tabs.Tab key={id} value={id} className="flex items-center gap-2 whitespace-nowrap text-[13px]">
              <Icon aria-hidden="true" className="size-4" />
              {label}
            </Tabs.Tab>
          ))}
          <Tabs.Indicator className="workspace-indicator" />
        </Tabs.List>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5 xl:px-8">
        <Tabs.Panel value="general" className="animate-enter grid items-start gap-4 @4xl:grid-cols-[1.4fr_1fr]">
          <GithubSettings connection={connection} onChanged={onChanged} />
          <section className="space-y-4 rounded-xl bg-card p-5">
            <h3>Apariencia</h3>
            <div className="grid grid-cols-2 gap-2">
              {(["light", "dark"] as const).map((mode) => (
                <Button key={mode} size="lg" variant={theme === mode ? "default" : "secondary"}
                  aria-pressed={theme === mode} onClick={() => setTheme(mode)}>
                  {mode === "dark" ? <><MoonIcon />Oscuro</> : <><SunIcon />Claro</>}
                </Button>
              ))}
            </div>
          </section>
        </Tabs.Panel>
        <Tabs.Panel value="providers" className="animate-enter">
          <ProviderSettings />
        </Tabs.Panel>
        <Tabs.Panel value="vault" className="animate-enter">
          <VaultSettings />
        </Tabs.Panel>
        <Tabs.Panel value="updates" className="animate-enter max-w-3xl rounded-xl bg-card p-5">
          <UpdaterSection />
        </Tabs.Panel>
      </div>
    </Tabs.Root>
  );
}
