import { beforeEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { api } from "@/lib/api";
import type { Project } from "@/lib/bindings";

import { GithubTab } from "./GithubTab";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      githubConnection: vi.fn(),
      githubPulls: vi.fn(),
      githubPullDetail: vi.fn(),
      githubActions: vi.fn(),
      githubReleases: vi.fn(),
      githubCreateRelease: vi.fn(),
      githubRateLimit: vi.fn(),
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
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <GithubTab project={project} />
    </QueryClientProvider>,
  );
}

describe("GithubTab", () => {
  beforeEach(() => {
    vi.mocked(api.githubConnection).mockResolvedValue({
      login: "mla",
      owners: ["mla"],
    });
    vi.mocked(api.githubPulls).mockResolvedValue([
      {
        number: 12,
        title: "Add feature",
        author: "mla",
        head: "feature",
        base: "main",
        draft: false,
        updatedAt: "2026-12-01T10:00:00Z",
        url: "https://github.com/mla/demo/pull/12",
      },
    ]);
    vi.mocked(api.githubPullDetail).mockResolvedValue({
      number: 12,
      title: "Add feature",
      body: "Detalles",
      author: "mla",
      head: "feature",
      base: "main",
      draft: false,
      updatedAt: "2026-12-01T10:00:00Z",
      url: "https://github.com/mla/demo/pull/12",
      checks: [],
    });
    vi.mocked(api.githubActions).mockResolvedValue([]);
    vi.mocked(api.githubReleases).mockResolvedValue([]);
    vi.mocked(api.githubRateLimit).mockResolvedValue({
      limit: 5000,
      remaining: 4321,
      resetAt: 1767225600,
    });
    vi.mocked(api.githubCreateRelease).mockResolvedValue({
      tag: "v1.0.0",
      name: null,
      draft: false,
      prerelease: false,
      createdAt: "2026-12-01T10:00:00Z",
      url: "https://github.com/mla/demo/releases/tag/v1.0.0",
      body: null,
    });
  });

  it("muestra las pull requests y el rate limit", async () => {
    renderTab();

    expect(await screen.findByText(/Add feature/i)).toBeInTheDocument();
    expect(screen.getByText(/4321\/5000/)).toBeInTheDocument();
  });

  it("valida el tag antes de crear una release", async () => {
    const user = userEvent.setup();
    renderTab();

    await user.click(
      await screen.findByRole("tab", { name: /releases/i }),
    );
    await user.click(screen.getByRole("button", { name: /nueva release/i }));
    await user.click(screen.getByRole("button", { name: /^crear$/i }));

    expect(await screen.findByRole("alert")).toHaveTextContent(/tag/i);
    expect(api.githubCreateRelease).not.toHaveBeenCalled();
  });

  it("avisa si el proyecto no está vinculado a GitHub", () => {
    render(
      <QueryClientProvider
        client={
          new QueryClient({ defaultOptions: { queries: { retry: false } } })
        }
      >
        <GithubTab
          project={{ ...project, githubOwner: null, githubRepo: null }}
        />
      </QueryClientProvider>,
    );
    expect(screen.getByText(/no está vinculado/i)).toBeInTheDocument();
  });
});
