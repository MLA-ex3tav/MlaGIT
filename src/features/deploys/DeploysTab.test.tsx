import { beforeEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";

import { api } from "@/lib/api";
import type { Project } from "@/lib/bindings";

import { DeploysTab } from "./DeploysTab";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/plugin-notification", () => ({
  isPermissionGranted: vi.fn().mockResolvedValue(false),
  requestPermission: vi.fn().mockResolvedValue("denied"),
  sendNotification: vi.fn(),
}));

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      providersDeploys: vi.fn(),
    },
  };
});

const project: Project = {
  id: "p1",
  name: "demo",
  path: "C:/demo",
  remoteUrl: null,
  defaultBranch: "main",
  githubOwner: "mla",
  githubRepo: "demo",
  createdAt: "2026-12-06T00:00:00Z",
  lastOpenedAt: null,
};

describe("DeploysTab", () => {
  beforeEach(() => {
    vi.mocked(api.providersDeploys).mockResolvedValue([
      {
        provider: "vercel",
        externalLabel: "demo",
        webUrl: "https://vercel.com",
        state: "success",
        deployUrl: "https://demo.vercel.app",
        commitSha: "abc1234567",
        commitMessage: "fix: algo",
        createdAt: "2026-12-01T10:00:00Z",
        checkedAt: "2026-12-06T10:00:00Z",
        configured: true,
        error: null,
      },
      {
        provider: "netlify",
        externalLabel: "demo-site",
        webUrl: null,
        state: "unknown",
        deployUrl: null,
        commitSha: null,
        commitMessage: null,
        createdAt: null,
        checkedAt: null,
        configured: false,
        error: null,
      },
    ]);
  });

  it("muestra tarjetas de deploy y el estado", async () => {
    render(
      <QueryClientProvider
        client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
      >
        <DeploysTab project={project} />
      </QueryClientProvider>,
    );

    expect(await screen.findByText("Vercel")).toBeInTheDocument();
    expect(screen.getByText("Netlify")).toBeInTheDocument();
    expect(screen.getByText("OK")).toBeInTheDocument();
    expect(screen.getByText(/abc1234/)).toBeInTheDocument();
    expect(
      screen.getByText(/configura el token en ajustes/i),
    ).toBeInTheDocument();
  });
});
