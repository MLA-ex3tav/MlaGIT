import { beforeEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { api } from "@/lib/api";
import type { Project } from "@/lib/bindings";

import { PublishPanel } from "./PublishPanel";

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
      publishLastVersion: vi.fn(),
      publishSetSigning: vi.fn(),
      publishClearSigning: vi.fn(),
      publishImportSigning: vi.fn(),
      publishGenerateSigning: vi.fn(),
      publishSimulateUpdate: vi.fn(),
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

function renderPanel() {
  return render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <PublishPanel project={project} />
    </QueryClientProvider>,
  );
}

describe("PublishPanel", () => {
  beforeEach(() => {
    vi.mocked(api.publishLastVersion).mockResolvedValue({
      version: null,
      source: null,
      url: null,
    });
    vi.mocked(api.publishSetSigning).mockResolvedValue(null);
    vi.mocked(api.publishClearSigning).mockResolvedValue(null);
    vi.mocked(api.providersDeploy).mockResolvedValue({
      provider: "vercel",
      triggered: true,
      message: "Deploy lanzado en Vercel",
      url: "https://demo.vercel.app",
    });
    vi.mocked(api.publishRelease).mockResolvedValue({
      release: {
        tag: "v0.2.0",
        name: "v0.2.0",
        draft: false,
        prerelease: false,
        createdAt: "2026-12-06T00:00:00Z",
        url: "https://github.com/mla/demo/releases/tag/v0.2.0",
        body: null,
      },
      uploaded: ["app_0.2.0_x64.msi"],
      errors: [],
    });
    vi.mocked(api.publishBuild).mockResolvedValue({
      success: true,
      command: "npm run build",
      output: "ok",
      durationMs: 1200,
      exitCode: 0,
      artifacts: ["C:/bundle/app_0.2.0_x64.msi"],
      artifactsDir: "C:/demo/MlaGIT/0.2.0",
    });
  });

  it("en un proyecto web solo muestra desplegar, sin compilar", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "1.2.3",
      kind: "vite",
      framework: "Vite",
      buildCommand: "npm run build",
      isWeb: true,
      requiresSigning: false,
      signingConfigured: false,
      signingCandidates: [],
      lastCompiledVersion: "1.0.3",
      lastCompiledAt: "2026-12-06T19:00:00Z",
      lastCompiledDir: "C:/demo/MlaGIT/1.0.3",
      webProviders: ["vercel"],
    });

    renderPanel();

    await user.click(
      await screen.findByRole("button", { name: /desplegar en vercel/i }),
    );
    expect(api.providersDeploy).toHaveBeenCalledWith("p1", "vercel");
    expect(
      screen.queryByRole("button", { name: /compilar/i }),
    ).not.toBeInTheDocument();
  });

  it("en escritorio muestra compilar y publicar en GitHub", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "0.2.0",
      kind: "tauri",
      framework: "Tauri",
      buildCommand: "npm run tauri build",
      isWeb: false,
      requiresSigning: false,
      signingConfigured: false,
      signingCandidates: [],
      lastCompiledVersion: "1.0.3",
      lastCompiledAt: "2026-12-06T19:00:00Z",
      lastCompiledDir: "C:/demo/MlaGIT/1.0.3",
      webProviders: [],
    });

    renderPanel();

    await user.click(
      await screen.findByRole("button", { name: /compilar v0\.2\.0/i }),
    );
    expect(api.publishBuild).toHaveBeenCalledWith("p1", "0.2.0");
    expect(
      screen.getByText(/app_0\.2\.0_x64\.msi/i),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", {
        name: /publicar en github (v)?0\.2\.0/i,
      }),
    );
    expect(api.publishRelease).toHaveBeenCalledWith("p1", "0.2.0");
    expect(
      await screen.findByText(/archivos subidos a github/i),
    ).toBeInTheDocument();
  });

  it("muestra la última versión y sugiere el siguiente parche/menor/mayor", async () => {    const user = userEvent.setup();
    vi.mocked(api.publishLastVersion).mockResolvedValue({
      version: "v1.0.3",
      source: "GitHub",
      url: "https://github.com/mla/demo/releases/tag/v1.0.3",
    });
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "0.1.0",
      kind: "tauri",
      framework: "Tauri",
      buildCommand: "npm run tauri build",
      isWeb: false,
      requiresSigning: false,
      signingConfigured: false,
      signingCandidates: [],
      lastCompiledVersion: "1.0.3",
      lastCompiledAt: "2026-12-06T19:00:00Z",
      lastCompiledDir: "C:/demo/MlaGIT/1.0.3",
      webProviders: [],
    });

    renderPanel();

    expect(await screen.findByDisplayValue("1.0.4")).toBeInTheDocument();
    expect(screen.getByText(/última publicada/i)).toBeInTheDocument();
    expect(screen.getByText(/última compilada/i)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /menor 1\.1\.0/i }));
    expect(screen.getByDisplayValue("1.1.0")).toBeInTheDocument();
  });

  it("pide la clave de firma para builds de Tauri con updater", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "0.2.0",
      kind: "tauri",
      framework: "Tauri",
      buildCommand: "npm run tauri build",
      isWeb: false,
      webProviders: [],
      requiresSigning: true,
      signingConfigured: false,
      signingCandidates: [],
      lastCompiledVersion: "1.0.3",
      lastCompiledAt: "2026-12-06T19:00:00Z",
      lastCompiledDir: "C:/demo/MlaGIT/1.0.3",
    });

    renderPanel();

    expect(
      await screen.findByText(/firma de actualizaciones/i),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /compilar v0\.2\.0/i }),
    ).not.toBeDisabled();

    await user.click(screen.getByText(/firma de actualizaciones/i));
    await user.type(
      screen.getByPlaceholderText(/clave privada/i),
      "clave-secreta",
    );
    await user.click(screen.getByRole("button", { name: /guardar clave/i }));

    expect(api.publishSetSigning).toHaveBeenCalledWith(
      "p1",
      "clave-secreta",
      undefined,
    );
  });

  it("simula la actualización y verifica la firma", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "0.2.0",
      kind: "tauri",
      framework: "Tauri",
      buildCommand: "npm run tauri build",
      isWeb: false,
      requiresSigning: true,
      signingConfigured: false,
      signingCandidates: [],
      lastCompiledVersion: "0.1.0",
      lastCompiledAt: "2026-12-06T19:00:00Z",
      lastCompiledDir: "C:/demo/MlaGIT/0.1.0",
      webProviders: [],
    });
    vi.mocked(api.publishSimulateUpdate).mockResolvedValue({
      endpoint: "https://example.test/latest.json",
      reachable: true,
      currentVersion: "0.2.0",
      installedVersion: "0.1.0",
      latestVersion: "0.2.0",
      publishedAt: "2026-12-06T23:31:15Z",
      updateAvailable: true,
      platform: "windows-x86_64",
      assetUrl: "https://example.test/FicaTostadoresAPPv2-0.2.0.exe",
      assetSize: 5277613,
      signatureKeyId: "704373B4C0D4BF53",
      publicKeyId: "704373B4C0D4BF53",
      keyMatches: true,
      signatureValid: true,
      notes: "",
      error: null,
    });

    renderPanel();

    await user.click(
      await screen.findByRole("button", { name: /simular actualización/i }),
    );

    expect(api.publishSimulateUpdate).toHaveBeenCalledWith("p1");
    expect(await screen.findByText(/simulación ok/i)).toBeInTheDocument();
    expect(
      screen.getByText(/704373B4C0D4BF53 \/ 704373B4C0D4BF53/),
    ).toBeInTheDocument();
    expect(screen.getByText(/válida/i)).toBeInTheDocument();
  });
});
