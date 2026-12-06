import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { api } from "@/lib/api";
import type { ProviderId, ProviderInfo } from "@/lib/bindings";
import { providerLabels } from "@/lib/format";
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
    <div className="flex flex-wrap items-center gap-2 rounded-lg border p-3">
      <div className="min-w-32">
        <p className="text-sm font-medium">{providerLabels[id]}</p>
        <p className="text-xs text-muted-foreground">
          {info?.hasToken
            ? `${strings.providers.connectedAs} ${info.accountLabel ?? "—"}`
            : strings.providers.notConnected}
        </p>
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
          />
          <Button
            size="xs"
            onClick={submit}
            disabled={connect.isPending}
          >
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

  return (
    <section className="space-y-3">
      <h3 className="text-sm font-medium">{strings.providers.title}</h3>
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
