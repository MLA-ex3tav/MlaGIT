import { beforeEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { api } from "@/lib/api";
import type { Project } from "@/lib/bindings";

import { BranchesTab } from "./BranchesTab";

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      gitBranches: vi.fn(),
      gitCreateBranch: vi.fn(),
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

function renderTab() {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <BranchesTab project={project} />
    </QueryClientProvider>,
  );
}

describe("BranchesTab", () => {
  beforeEach(() => {
    vi.mocked(api.gitBranches).mockResolvedValue([]);
    vi.mocked(api.gitCreateBranch).mockResolvedValue(null);
  });

  it("valida que el nombre no esté vacío", async () => {
    const user = userEvent.setup();
    renderTab();

    await user.click(screen.getByRole("button", { name: /crear branch/i }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      /obligatorio/i,
    );
    expect(api.gitCreateBranch).not.toHaveBeenCalled();
  });

  it("crea una branch con checkout", async () => {
    const user = userEvent.setup();
    renderTab();

    await user.type(
      screen.getByLabelText(/crear branch/i),
      "feature/login",
    );
    await user.click(screen.getByRole("button", { name: /crear branch/i }));

    expect(api.gitCreateBranch).toHaveBeenCalledWith(
      "p1",
      "feature/login",
      true,
    );
  });
});
