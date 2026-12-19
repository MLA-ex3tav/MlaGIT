import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { api } from "@/lib/api";
import type { CleanupReport } from "@/lib/bindings";

import { CleanupPanel } from "./CleanupPanel";

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      envCleanupScan: vi.fn(),
      envCleanupRun: vi.fn(),
    },
  };
});

const sampleReport: CleanupReport = {
  items: [
    {
      id: "cache:src-tauri/target",
      kind: "cache",
      title: "Caché de compilación Rust (src-tauri/target)",
      description: "Artefactos intermedios de Cargo/Tauri.",
      path: "src-tauri/target",
      sizeBytes: 48.9 * 1024 * 1024 * 1024,
      fileCount: 43253,
      safe: true,
      actionLabel: "Borrar",
    },
    {
      id: "config:cargo-profiles:src-tauri/Cargo.toml",
      kind: "config",
      title: "Optimizar perfiles en src-tauri/Cargo.toml",
      description: "Añade [profile.dev] y [profile.release].",
      path: "src-tauri/Cargo.toml",
      sizeBytes: 0,
      fileCount: 1,
      safe: true,
      actionLabel: "Optimizar",
    },
    {
      id: "cache:node_modules",
      kind: "cache",
      title: "Dependencias instaladas (node_modules)",
      description: "Requiere reinstalar dependencias.",
      path: "node_modules",
      sizeBytes: 420 * 1024 * 1024,
      fileCount: 18000,
      safe: false,
      actionLabel: "Borrar",
    },
  ],
  totalReclaimableBytes: 49.3 * 1024 * 1024 * 1024,
  safeReclaimableBytes: 48.9 * 1024 * 1024 * 1024,
  scannedAt: "2026-12-18T00:00:00Z",
};

function renderPanel() {
  return render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <CleanupPanel projectId="p1" />
    </QueryClientProvider>,
  );
}

describe("CleanupPanel", () => {
  beforeEach(() => {
    vi.mocked(api.envCleanupScan).mockReset();
    vi.mocked(api.envCleanupRun).mockReset();
  });

  it("escanea al abrir y limpia todo lo seguro con un solo clic sin incluir node_modules", async () => {
    const user = userEvent.setup();
    vi.mocked(api.envCleanupScan).mockResolvedValue(sampleReport);
    vi.mocked(api.envCleanupRun).mockResolvedValue({
      cleaned: [
        "Caché de compilación Rust (src-tauri/target)",
        "Optimizar perfiles en src-tauri/Cargo.toml",
      ],
      freedBytes: 48.9 * 1024 * 1024 * 1024,
      errors: [],
      report: {
        items: [sampleReport.items[2]!],
        totalReclaimableBytes: 420 * 1024 * 1024,
        safeReclaimableBytes: 0,
        scannedAt: "2026-12-18T00:01:00Z",
      },
    });

    renderPanel();
    expect(api.envCleanupScan).not.toHaveBeenCalled();

    await user.click(screen.getByText(/limpieza y espacio/i));
    expect(await screen.findByText(/src-tauri\/target/i)).toBeInTheDocument();
    expect(screen.getByText("48.90 GB")).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: /limpiar todo lo seguro/i }),
    );
    expect(api.envCleanupRun).toHaveBeenCalledWith("p1", [
      "cache:src-tauri/target",
      "config:cargo-profiles:src-tauri/Cargo.toml",
    ]);
  });
});
