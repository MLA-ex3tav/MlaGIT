import { useEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, toAppError } from "@/lib/api";
import type { DeviceCode } from "@/lib/bindings";
import { strings } from "@/lib/strings";

const CLIENT_ID_KEY = "mlagit:github-oauth-client-id";
const OAUTH_APP_URL = "https://github.com/settings/applications/new";

export function GithubOAuthLogin({ onChanged }: { onChanged: () => void }) {
  const [clientId, setClientId] = useState(
    () => localStorage.getItem(CLIENT_ID_KEY) ?? "",
  );
  const [code, setCode] = useState<DeviceCode | null>(null);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const onChangedRef = useRef(onChanged);

  useEffect(() => {
    onChangedRef.current = onChanged;
  }, [onChanged]);

  useEffect(() => {
    if (!code) return;
    let cancelled = false;
    let timer: number | undefined;
    let interval = Math.max(5, code.interval || 5);
    const currentClientId = clientId.trim();

    const tick = async () => {
      try {
        const result = await api.githubDevicePoll(
          currentClientId,
          code.deviceCode,
        );
        if (cancelled) return;

        if (result.status === "complete") {
          setCode(null);
          toast.success(strings.toast.githubConnected);
          onChangedRef.current();
          return;
        }

        if (result.status === "pending") {
          timer = window.setTimeout(tick, interval * 1000);
          return;
        }

        if (result.status === "slow_down") {
          interval += 5;
          timer = window.setTimeout(tick, interval * 1000);
          return;
        }

        setError(
          result.status === "expired"
            ? strings.settings.oauthExpired
            : result.status === "denied"
              ? strings.settings.oauthDenied
              : (result.error ?? strings.settings.oauthError),
        );
        setCode(null);
      } catch (cause) {
        if (cancelled) return;
        setError(toAppError(cause).message);
        setCode(null);
      }
    };

    timer = window.setTimeout(tick, interval * 1000);
    return () => {
      cancelled = true;
      if (timer) window.clearTimeout(timer);
    };
  }, [code, clientId]);

  async function startLogin() {
    const trimmed = clientId.trim();
    if (!trimmed) {
      setError(strings.settings.oauthClientId);
      return;
    }

    localStorage.setItem(CLIENT_ID_KEY, trimmed);
    setStarting(true);
    setError(null);
    try {
      const next = await api.githubDeviceStart(trimmed);
      setCode(next);
      await openUrl(next.verificationUri);
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setStarting(false);
    }
  }

  async function copyCode() {
    if (!code) return;
    try {
      await navigator.clipboard.writeText(code.userCode);
      toast.success(strings.settings.oauthCopied);
    } catch {
      /* El usuario puede copiarlo a mano. */
    }
  }

  if (code) {
    return (
      <div className="space-y-2.5">
        <p className="text-[12.5px] text-muted-foreground">
          {strings.settings.oauthCodeHint}
        </p>
        <div className="flex flex-wrap items-center gap-2">
          <code className="rounded-md border border-border/70 bg-background/60 px-3 py-2 font-mono text-lg tracking-[0.2em]">
            {code.userCode}
          </code>
          <Button size="xs" variant="outline" onClick={() => void copyCode()}>
            {strings.settings.oauthCopy}
          </Button>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button
            variant="outline"
            onClick={() => void openUrl(code.verificationUri)}
          >
            {strings.settings.oauthOpen}
          </Button>
          <Button
            variant="outline"
            onClick={() => {
              setCode(null);
              setError(null);
            }}
          >
            {strings.settings.oauthCancel}
          </Button>
        </div>
        <p className="text-[11.5px] text-muted-foreground">
          {strings.settings.oauthWaiting}
        </p>
        {error ? (
          <p role="alert" className="text-[12.5px] text-destructive">
            {error}
          </p>
        ) : null}
      </div>
    );
  }

  return (
    <div className="space-y-2.5">
      <p className="text-[12.5px] text-muted-foreground">
        {strings.settings.loginWithGithubHint}
      </p>

      <div className="space-y-1.5">
        <Label
          htmlFor="github-oauth-client-id"
          className="text-[11px] text-muted-foreground"
        >
          {strings.settings.oauthClientId}
        </Label>
        <Input
          id="github-oauth-client-id"
          autoComplete="off"
          className="h-9"
          value={clientId}
          placeholder={strings.settings.oauthClientIdPlaceholder}
          onChange={(event) => setClientId(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              void startLogin();
            }
          }}
        />
        <button
          type="button"
          onClick={() => void openUrl(OAUTH_APP_URL)}
          className="text-[11px] text-muted-foreground underline decoration-border underline-offset-4 hover:text-foreground"
        >
          {strings.settings.oauthCreateApp}
        </button>
      </div>

      <p className="text-[11px] leading-relaxed text-muted-foreground">
        {strings.settings.oauthSetupHint}
      </p>

      {error ? (
        <p role="alert" className="text-[12.5px] text-destructive">
          {error}
        </p>
      ) : null}

      <div className="flex justify-end">
        <Button
          onClick={() => void startLogin()}
          disabled={starting || !clientId.trim()}
        >
          {starting
            ? strings.common.working
            : strings.settings.loginWithGithub}
        </Button>
      </div>
    </div>
  );
}
