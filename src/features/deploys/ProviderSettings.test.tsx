import { beforeEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { api } from "@/lib/api";
import type { ProviderInfo } from "@/lib/bindings";

import { ProviderSettings } from "./ProviderSettings";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      providersList: vi.fn(),
      providersDetect: vi.fn(),
      providersImportDetected: vi.fn(),
      providersSetToken: vi.fn(),
      providersClearToken: vi.fn(),
      providersTest: vi.fn(),
    },
  };
});

const providers: ProviderInfo[] = [
  "vercel",
  "netlify",
  "cloudflare",
  "supabase",
  "fly",
].map((id) => ({
  id: id as ProviderInfo["id"],
  displayName: id,
  enabled: false,
  hasToken: false,
  accountLabel: null,
}));

describe("ProviderSettings", () => {
  beforeEach(() => {
    vi.mocked(api.providersList).mockResolvedValue(providers);
    vi.mocked(api.providersDetect).mockResolvedValue([
      {
        provider: "vercel",
        source: "Vercel CLI",
        masked: "••••abcd",
      },
    ]);
    vi.mocked(api.providersImportDetected).mockResolvedValue({
      ok: true,
      accountLabel: "mla",
      message: "conectado",
    });
  });

  it("muestra los tokens detectados y los importa", async () => {
    const user = userEvent.setup();
    render(
      <QueryClientProvider
        client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
      >
        <ProviderSettings />
      </QueryClientProvider>,
    );

    expect(await screen.findByText(/Vercel CLI/)).toBeInTheDocument();
    expect(screen.getByText(/••••abcd/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^usar$/i }));
    expect(api.providersImportDetected).toHaveBeenCalledWith("vercel");
  });
});
