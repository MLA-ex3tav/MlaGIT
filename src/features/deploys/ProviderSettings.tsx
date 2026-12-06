import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ProviderIcon } from "@/components/brand-icon";
import { ErrorState, LoadingState } from "@/components/state";
import { api } from "@/lib/api";
import type { ProviderId, ProviderInfo } from "@/lib/bindings";
import { providerLabels, providerTokenUrls } from "@/lib/format";
import { strings } from "@/lib/strings";

import { useProviderAction, useProviders } from "./hooks";

const supported: ProviderId[] = [
  "vercel",
  "netlify",
  "cloudflare",
  "supabase",
  "fly",
];

function ProviderRow({
  id,
  info,
}: {
  id: ProviderId;
  info: ProviderInfo | undefined;
}) {
  const [token, setToken] = useState("");
  const [error, setError] = useState<string | null>(null);

  const connect = useProviderAction(
    (input: { id: ProviderId; token: string }) =>
      api.providersSetToken(input.id, input.token),
    () => {
      toast.success(strings.providers.connectToast);
      setToken("");
    },
  );
  const disconnect = useProviderAction(
    (providerId: ProviderId) => api.providersClearToken(providerId),
    () => toast.success(strings.providers.disconnectToast),
  );
  const test = useProviderAction(
    (providerId: ProviderId) => api.providersTest(providerId),
    (health) => {
      if (health.ok) toast.success(strings.providers.testOk);
      else toast.error(health.message ?? strings.providers.notConnected);
    },
  );

  function submit() {
    if (!token.trim()) {
      setError(strings.providers.tokenRequired);
      return;
    }
    setError(null);
    connect.mutate({ id, token: token.trim() });
  }

  return (
    <div className="flex flex-wrap items-center gap-2 border-b py-3 last:border-b-0">
      <div className="min-w-40">
        <p className="flex items-center gap-1.5 text-sm font-medium">
          <ProviderIcon provider={id} className="size-3.5" />
          {providerLabels[id]}
        </p>
        <p className="text-xs text-muted-foreground">
          {info?.hasToken
            ? `${strings.providers.connectedAs} ${info.accountLabel ?? "—"}`
            : strings.providers.notConnected}
        </p>
        <button
          type="button"
          onClick={() => void openUrl(providerTokenUrls[id])}
          className="mt-0.5 text-[11px] text-muted-foreground underline-offset-2 hover:underline"
        >
          {strings.providers.getToken}
        </button>
      </div>

      {info?.hasToken ? (
        <div className="ml-auto flex gap-2">
          <Button
            size="xs"
            variant="outline"
            onClick={() => test.mutate(id)}
            disabled={test.isPending}
          >
            {strings.providers.test}
          </Button>
          <Button
            size="xs"
            variant="destructive"
            onClick={() => disconnect.mutate(id)}
            disabled={disconnect.isPending}
          >
            {strings.providers.disconnect}
          </Button>
        </div>
      ) : (
        <div className="ml-auto flex flex-1 items-center justify-end gap-2">
          <Input
            type="password"
            autoComplete="off"
            className="max-w-64"
            placeholder={strings.providers.tokenPlaceholder}
            aria-label={`Token ${providerLabels[id]}`}
            value={token}
            onChange={(event) => setToken(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                submit();
              }
            }}
          />
          <Button size="xs" onClick={submit} disabled={connect.isPending}>
            {connect.isPending
              ? strings.common.working
              : strings.providers.connect}
          </Button>
        </div>
      )}

      {error ? (
        <p role="alert" className="w-full text-sm text-destructive">
          {error}
        </p>
      ) : null}
    </div>
  );
}

export function ProviderSettings() {
  const providers = useProviders();
  const detected = useQuery({
    queryKey: ["providers", "detected"],
    queryFn: api.providersDetect,
    staleTime: 60_000,
  });
  const importDetected = useProviderAction(
    (providerId: ProviderId) => api.providersImportDetected(providerId),
    () => toast.success(strings.providers.connectToast),
  );

  return (
    <section className="space-y-3">
      <h3 className="text-sm font-medium">{strings.providers.title}</h3>

      {detected.data && detected.data.length > 0 ? (
        <div className="rounded-lg bg-muted/30 p-3">
          <p className="text-xs font-medium">
            {strings.providers.detectedTitle}
          </p>
          <ul className="mt-2 space-y-1">
            {detected.data.map((item) => (
              <li
                key={item.provider}
                className="flex flex-wrap items-center gap-2 text-xs"
              >
                <ProviderIcon provider={item.provider} className="size-3.5" />
                <span className="font-medium">
                  {providerLabels[item.provider]}
                </span>
                <span className="text-muted-foreground">
                  {item.source} · {item.masked}
                </span>
                <Button
                  size="xs"
                  className="ml-auto"
                  onClick={() => importDetected.mutate(item.provider)}
                  disabled={importDetected.isPending}
                >
                  {strings.providers.use}
                </Button>
              </li>
            ))}
          </ul>
          <p className="mt-2 text-[11px] text-muted-foreground">
            {strings.providers.detectedHint}
          </p>
        </div>
      ) : null}

      {providers.isLoading ? <LoadingState className="p-0" /> : null}
      {providers.isError ? (
        <ErrorState
          error={providers.error}
          onRetry={() => void providers.refetch()}
        />
      ) : null}

      {supported.map((id) => (
        <ProviderRow
          key={id}
          id={id}
          info={providers.data?.find((provider) => provider.id === id)}
        />
      ))}
      <p className="text-xs text-muted-foreground">
        {strings.providers.hint}
      </p>
    </section>
  );
}
