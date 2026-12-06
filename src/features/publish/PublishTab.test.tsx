import { beforeEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { api } from "@/lib/api";
import type { Project } from "@/lib/bindings";

import { PublishTab } from "./PublishTab";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      publishInfo: vi.fn(),
      publishBuild: vi.fn(),
      publishRelease: vi.fn(),
      providersDeploy: vi.fn(),
    },
  };
});

const project: Project = {
  id: "p1",
  name: "demo",
  path: "C:/demo",
  remoteUrl: "https://github.com/mla/demo.git",
  defaultBranch: "main",
  githubOwner: "mla",
  githubRepo: "demo",
  createdAt: "2026-12-06T00:00:00Z",
  lastOpenedAt: null,
};

function renderTab() {
  return render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <PublishTab project={project} />
    </QueryClientProvider>,
  );
}

describe("PublishTab", () => {
  beforeEach(() => {
    vi.mocked(api.providersDeploy).mockResolvedValue({
      provider: "vercel",
      triggered: true,
      message: "Deploy lanzado en Vercel",
      url: "https://demo.vercel.app",
    });
    vi.mocked(api.publishRelease).mockResolvedValue({
      tag: "v1.2.3",
      name: "v1.2.3",
      draft: false,
      prerelease: false,
      createdAt: "2026-12-06T00:00:00Z",
      url: "https://github.com/mla/demo/releases/tag/v1.2.3",
      body: null,
    });
  });

  it("muestra la versión y despliega en el proveedor web", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "1.2.3",
      kind: "node",
      buildCommand: "npm run build",
      isWeb: true,
      webProviders: ["vercel"],
    });

    renderTab();

    expect(await screen.findByDisplayValue("1.2.3")).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: /desplegar en vercel/i }),
    );

    expect(api.providersDeploy).toHaveBeenCalledWith("p1", "vercel");
  });

  it("publica la versión en GitHub para apps de escritorio", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "0.2.0",
      kind: "tauri",
      buildCommand: "npm run tauri build",
      isWeb: false,
      webProviders: [],
    });

    renderTab();

    const button = await screen.findByRole("button", {
      name: /publicar en github v0\.2\.0/i,
    });
    await user.click(button);

    expect(api.publishRelease).toHaveBeenCalledWith("p1", "0.2.0");
  });
});
