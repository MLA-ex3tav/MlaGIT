import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const vaultSyncMock = vi.fn();
const vaultListMock = vi.fn();
const vaultRestoreMock = vi.fn();
const vaultRemoveEntryMock = vi.fn();
const vaultPassphraseStatusMock = vi.fn();
const vaultSetPassphraseMock = vi.fn();
const vaultRevealEntryMock = vi.fn();

vi.mock("@/lib/api", () => ({
  api: {
    vaultSync: (...args: unknown[]) => vaultSyncMock(...args),
    vaultList: (...args: unknown[]) => vaultListMock(...args),
    vaultRestore: (...args: unknown[]) => vaultRestoreMock(...args),
    vaultRemoveEntry: (...args: unknown[]) => vaultRemoveEntryMock(...args),
    vaultPassphraseStatus: (...args: unknown[]) =>
      vaultPassphraseStatusMock(...args),
    vaultSetPassphrase: (...args: unknown[]) => vaultSetPassphraseMock(...args),
    vaultRevealEntry: (...args: unknown[]) => vaultRevealEntryMock(...args),
  },
  toAppError: (err: unknown) => ({
    code: "INTERNAL",
    message: err instanceof Error ? err.message : "Error",
    retryable: false,
  }),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
  save: vi.fn(),
}));

import { VaultPanel } from "../VaultPanel";
import type { Project, VaultEntry } from "@/lib/bindings";

const project: Project = {
  id: "proj-1",
  name: "Demo",
  path: "D:/Projects/Demo",
  remoteUrl: null,
  defaultBranch: "main",
  githubOwner: null,
  githubRepo: null,
  createdAt: "2026-12-19T00:00:00Z",
  lastOpenedAt: null,
  isGitRepo: true,
  pathExists: true,
  hasCustomIcon: false,
};

function renderPanel() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(
    <QueryClientProvider client={client}>
      <VaultPanel project={project} />
    </QueryClientProvider>,
  );
}

describe("VaultPanel", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vaultPassphraseStatusMock.mockResolvedValue(false);
  });

  it("syncs automatically on mount and shows missing-local file ready to restore", async () => {
    const entries: VaultEntry[] = [
      {
        id: "e1",
        relPath: ".env.local",
        category: "env",
        sizeBytes: 128,
        backedUpAt: "2026-12-19T00:00:00Z",
        autoDetected: true,
        status: "missing_local",
      },
    ];
    vaultSyncMock.mockResolvedValue({
      entries,
      added: 0,
      updated: 0,
      unchanged: 1,
    });
    vaultRestoreMock.mockResolvedValue({
      restored: [".env.local"],
      skipped: [],
    });
    vaultListMock.mockResolvedValue([{ ...entries[0], status: "synced" }]);

    renderPanel();

    await waitFor(() => {
      expect(vaultSyncMock).toHaveBeenCalledWith("proj-1");
    });

    fireEvent.click(screen.getByText(/Bóveda de claves/i));

    await waitFor(() => {
      expect(screen.getByText(".env.local")).toBeInTheDocument();
      expect(screen.getByText("Falta en carpeta")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: /^Restaurar$/i }));

    await waitFor(() => {
      expect(vaultRestoreMock).toHaveBeenCalledWith("proj-1", "e1");
      expect(screen.getByText("Respaldado")).toBeInTheDocument();
    });
  });

  it("asks for the unlock key before revealing unencrypted content", async () => {
    vaultPassphraseStatusMock.mockResolvedValue(true);
    const entries: VaultEntry[] = [
      {
        id: "e1",
        relPath: ".env",
        category: "env",
        sizeBytes: 24,
        backedUpAt: "2026-12-19T00:00:00Z",
        autoDetected: true,
        status: "synced",
      },
    ];
    vaultSyncMock.mockResolvedValue({
      entries,
      added: 0,
      updated: 0,
      unchanged: 1,
    });
    vaultRevealEntryMock.mockResolvedValue({
      id: "e1",
      relPath: ".env",
      isText: true,
      textContent: "SECRET_KEY=12345",
      sizeBytes: 16,
    });

    renderPanel();
    fireEvent.click(screen.getByText(/Bóveda de claves/i));

    await waitFor(() => {
      expect(screen.getByText(".env")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: /Ver sin cifrar/i }));

    await waitFor(() => {
      expect(screen.getByLabelText(/Clave de la bóveda/i)).toBeInTheDocument();
    });

    fireEvent.change(screen.getByLabelText(/Clave de la bóveda/i), {
      target: { value: "mi-clave" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^Desbloquear$/i }));

    await waitFor(() => {
      expect(vaultRevealEntryMock).toHaveBeenCalledWith(
        "proj-1",
        "e1",
        "mi-clave",
      );
      expect(screen.getByText("SECRET_KEY=12345")).toBeInTheDocument();
    });
  });
});
