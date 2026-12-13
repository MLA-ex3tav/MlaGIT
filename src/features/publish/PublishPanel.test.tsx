import { beforeEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { api } from "@/lib/api";
import type { EnvironmentInfo, Project } from "@/lib/bindings";

import { PublishPanel } from "./PublishPanel";
import { usePreviewStore } from "./preview-store";
import { WebPreviewPane } from "./WebPreviewPane";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: vi.fn(() => ({})),
}));

vi.mock("@tauri-apps/api/dpi", () => ({
  LogicalPosition: vi.fn().mockImplementation((x: number, y: number) => ({ x, y })),
  LogicalSize: vi
    .fn()
    .mockImplementation((width: number, height: number) => ({ width, height })),
}));

vi.mock("@tauri-apps/api/webview", () => ({
  getAllWebviews: vi.fn().mockResolvedValue([]),
  Webview: class {
    close = vi.fn().mockResolvedValue(undefined);
    setPosition = vi.fn().mockResolvedValue(undefined);
    setSize = vi.fn().mockResolvedValue(undefined);
    show = vi.fn().mockResolvedValue(undefined);
    hide = vi.fn().mockResolvedValue(undefined);
  },
}));

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      publishInfo: vi.fn(),
      publishDevStatus: vi.fn(),
      publishDevRun: vi.fn(),
      publishDevStop: vi.fn(),
      publishWebPreview: vi.fn(),
      envRun: vi.fn(),
      openProjectPath: vi.fn(),
      publishBuild: vi.fn(),
      publishRelease: vi.fn(),
      publishReleasePreview: vi.fn(),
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

const defaultEnvironment: EnvironmentInfo = {
  runtime: "node",
  version: "22.12.0",
  systemVersion: "22.12.0",
  versionMismatch: null,
  packageManager: "npm",
  commands: {
    dev: "npm run dev",
    build: "npm run build",
    test: "npm run test",
  },
  env: {},
  port: 3000,
  autoPort: false,
  manifestPath: null,
  manifestError: null,
  source: "detected",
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
    usePreviewStore.getState().close();
    vi.mocked(api.publishLastVersion).mockResolvedValue({
      version: null,
      source: null,
      url: null,
    });
    vi.mocked(api.publishDevStatus).mockResolvedValue({
      running: false,
      pid: null,
      logPath: null,
    });
    vi.mocked(api.publishDevRun).mockResolvedValue({
      running: true,
      pid: 4321,
      logPath: "C:/demo/MlaGIT/dev.log",
    });
    vi.mocked(api.publishDevStop).mockResolvedValue(true);
    vi.mocked(api.publishWebPreview).mockResolvedValue({
      url: "http://localhost:3000",
    });
    vi.mocked(api.publishSetSigning).mockResolvedValue(null);
    vi.mocked(api.publishClearSigning).mockResolvedValue(null);
    vi.mocked(api.publishReleasePreview).mockResolvedValue({
      tag: "0.2.0",
      files: [
        { name: "app_0.2.0_x64.msi", size: 2048, generated: false },
        { name: "latest.json", size: null, generated: true },
      ],
    });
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
      compiledVersions: [],
      webProviders: ["vercel"],
      environment: defaultEnvironment,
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

  it("en web abre el servidor y el visor sin empaquetar", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishDevStatus)
      .mockResolvedValueOnce({ running: false, pid: null, logPath: null })
      .mockResolvedValue({
        running: true,
        pid: 4321,
        logPath: "C:/demo/MlaGIT/dev.log",
      });
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "1.2.3",
      kind: "next",
      framework: "Next.js",
      buildCommand: "npm run build",
      devCommand: "npm run dev",
      devUrl: "http://localhost:3000",
      isWeb: true,
      requiresSigning: false,
      signingConfigured: false,
      signingCandidates: [],
      lastCompiledVersion: "1.0.3",
      lastCompiledAt: "2026-12-06T19:00:00Z",
      lastCompiledDir: "C:/demo/MlaGIT/1.0.3",
      compiledVersions: [],
      webProviders: ["vercel"],
      environment: defaultEnvironment,
    });

    renderPanel();

    await user.click(
      await screen.findByRole("button", { name: /^testear$/i }),
    );
    expect(api.publishDevRun).toHaveBeenCalledWith("p1");
    expect(
      await screen.findByRole("button", { name: /^detener$/i }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /ver web/i }));
    expect(api.publishWebPreview).toHaveBeenCalledWith("p1");
    expect(usePreviewStore.getState()).toMatchObject({
      projectId: "p1",
      url: "http://localhost:3000",
    });

    await user.click(screen.getByRole("button", { name: /^detener$/i }));
    expect(api.publishDevStop).toHaveBeenCalledWith("p1");
    expect(usePreviewStore.getState().projectId).toBeNull();
  });

  it("el visor alterna entre escritorio y el panel móvil", async () => {
    const user = userEvent.setup();

    render(
      <QueryClientProvider client={new QueryClient()}>
        <WebPreviewPane project={project} url="http://localhost:3000" />
      </QueryClientProvider>,
    );

    const pane = screen.getByRole("region", { name: "Ver web" });
    const mobile = screen.getByRole("button", { name: /móvil/i });
    const desktop = screen.getByRole("button", { name: /escritorio/i });
    expect(pane).toHaveClass("w-full", "h-full");

    await user.click(mobile);
    expect(mobile).toHaveAttribute("aria-pressed", "true");
    expect(pane).toHaveClass("w-[min(480px,100%)]", "h-full");

    await user.click(desktop);
    expect(desktop).toHaveAttribute("aria-pressed", "true");
    expect(pane).toHaveClass("w-full", "h-full");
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
      compiledVersions: [],
      webProviders: [],
      environment: defaultEnvironment,
    });

    renderPanel();

    // Están los tres botones: compilar, compilar y publicar, y publicar.
    expect(
      await screen.findByRole("button", { name: /^compilar v0\.2\.0$/i }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", {
        name: /compilar y publicar v0\.2\.0/i,
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /publicar en github 1\.0\.3/i }),
    ).toBeInTheDocument();

    // El botón combinado compila y, al terminar bien, abre la revisión para publicar.
    await user.click(
      screen.getByRole("button", {
        name: /compilar y publicar v0\.2\.0/i,
      }),
    );
    expect(api.publishBuild).not.toHaveBeenCalled();
    expect(
      screen.getByRole("dialog", { name: /compilar y publicar v0\.2\.0/i }),
    ).toBeInTheDocument();
    await user.click(
      await screen.findByRole("button", { name: /^compilar y publicar$/i }),
    );
    expect(api.publishBuild).toHaveBeenCalledWith("p1", "0.2.0");
    expect(screen.getByDisplayValue("0.2.1")).toBeInTheDocument();
    expect(api.publishReleasePreview).toHaveBeenCalledWith("p1", "0.2.0");

    expect(await screen.findByText("latest.json")).toBeInTheDocument();
    await user.click(
      await screen.findByRole("button", { name: /publicar ahora/i }),
    );
    expect(api.publishRelease).toHaveBeenCalledWith("p1", "0.2.0");
    expect(
      await screen.findByText(/archivos subidos a github/i),
    ).toBeInTheDocument();
  });

  it("si la compilación falla, el botón combinado no publica", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishBuild).mockClear();
    vi.mocked(api.publishReleasePreview).mockClear();
    vi.mocked(api.publishRelease).mockClear();
    vi.mocked(api.publishBuild).mockResolvedValueOnce({
      success: false,
      command: "npm run tauri build",
      output: "boom",
      durationMs: 10,
      exitCode: 1,
      artifacts: [],
      artifactsDir: null,
    });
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
      compiledVersions: [],
      webProviders: [],
      environment: defaultEnvironment,
    });

    renderPanel();

    await user.click(
      await screen.findByRole("button", {
        name: /compilar y publicar v0\.2\.0/i,
      }),
    );
    await user.click(
      await screen.findByRole("button", { name: /^compilar y publicar$/i }),
    );

    expect(api.publishBuild).toHaveBeenCalledWith("p1", "0.2.0");
    expect(await screen.findByText("boom")).toBeInTheDocument();
    expect(api.publishReleasePreview).not.toHaveBeenCalled();
    expect(api.publishRelease).not.toHaveBeenCalled();
  });

  it("abre y detiene la app sin empaquetar", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "0.2.0",
      kind: "tauri",
      framework: "Tauri",
      buildCommand: "npm run tauri build",
      devCommand: "npm run tauri dev",
      isWeb: false,
      requiresSigning: false,
      signingConfigured: false,
      signingCandidates: [],
      lastCompiledVersion: "1.0.3",
      lastCompiledAt: "2026-12-06T19:00:00Z",
      lastCompiledDir: "C:/demo/MlaGIT/1.0.3",
      compiledVersions: [],
      webProviders: [],
      environment: defaultEnvironment,
    });

    renderPanel();

    await user.click(
      await screen.findByRole("button", { name: /^testear$/i }),
    );
    expect(api.publishDevRun).toHaveBeenCalledWith("p1");

    expect(
      await screen.findByRole("button", { name: /^detener$/i }),
    ).toBeInTheDocument();
    expect(screen.getByText(/PID 4321/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^detener$/i }));
    expect(api.publishDevStop).toHaveBeenCalledWith("p1");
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
      compiledVersions: [],
      webProviders: [],
      environment: defaultEnvironment,
    });

    renderPanel();

    expect(await screen.findByDisplayValue("1.0.4")).toBeInTheDocument();
    expect(screen.getByText(/última publicada/i)).toBeInTheDocument();
    expect(screen.getByText(/última compilada/i)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /menor 1\.1\.0/i }));
    expect(screen.getByDisplayValue("1.1.0")).toBeInTheDocument();
  });

  it("avisa si la versión ya está compilada y sugiere la siguiente", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishBuild).mockClear();
    vi.mocked(api.publishLastVersion).mockResolvedValue({
      version: "v1.0.3",
      source: "GitHub",
      url: "https://github.com/mla/demo/releases/tag/v1.0.3",
    });
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "1.0.3",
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
      compiledVersions: [],
      webProviders: [],
      environment: defaultEnvironment,
    });

    renderPanel();

    const input = await screen.findByDisplayValue("1.0.4");
    // Vuelve a escribir la versión ya compilada/publicada.
    await user.clear(input);
    await user.type(input, "1.0.3");
    await user.click(
      screen.getByRole("button", { name: /compilar y publicar v1\.0\.3/i }),
    );

    expect(
      await screen.findByText(/ya está compilada y publicada/i),
    ).toBeInTheDocument();
    expect(api.publishBuild).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: /usar v1\.0\.4/i }));
    expect(screen.getByDisplayValue("1.0.4")).toBeInTheDocument();
    expect(screen.queryByText(/ya está compilada/i)).not.toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: /^compilar y publicar$/i }),
    );
    expect(api.publishBuild).toHaveBeenCalledWith("p1", "1.0.4");
  });

  it("no ofrece publicar si la compilada ya está publicada", async () => {
    vi.mocked(api.publishLastVersion).mockResolvedValue({
      version: "v1.0.3",
      source: "GitHub",
      url: "https://github.com/mla/demo/releases/tag/v1.0.3",
    });
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "1.0.3",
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
      compiledVersions: [],
      webProviders: [],
      environment: defaultEnvironment,
    });

    renderPanel();

    expect(await screen.findByText(/última compilada/i)).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /publicar en github/i }),
    ).not.toBeInTheDocument();
  });

  it("ofrece publicar cuando hay una compilada nueva", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishReleasePreview).mockResolvedValueOnce({
      tag: "v1.0.4",
      files: [{ name: "app_1.0.4_x64.msi", size: 2048, generated: false }],
    });
    vi.mocked(api.publishLastVersion).mockResolvedValue({
      version: "v1.0.3",
      source: "GitHub",
      url: "https://github.com/mla/demo/releases/tag/v1.0.3",
    });
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "1.0.4",
      kind: "tauri",
      framework: "Tauri",
      buildCommand: "npm run tauri build",
      isWeb: false,
      requiresSigning: false,
      signingConfigured: false,
      signingCandidates: [],
      lastCompiledVersion: "1.0.4",
      lastCompiledAt: "2026-12-06T19:00:00Z",
      lastCompiledDir: "C:/demo/MlaGIT/1.0.4",
      compiledVersions: [],
      webProviders: [],
      environment: defaultEnvironment,
    });

    renderPanel();

    // El botón Publicar independiente publica sin recompilar, y el
    // combinado sigue presente junto a los otros dos.
    expect(
      await screen.findByRole("button", {
        name: /compilar y publicar v1\.0\.4/i,
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /^compilar v1\.0\.4$/i }),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", {
        name: /publicar en github v1\.0\.4/i,
      }),
    );
    expect(api.publishBuild).not.toHaveBeenCalled();
    expect(api.publishReleasePreview).toHaveBeenCalledWith("p1", "v1.0.4");
    expect(await screen.findByText("app_1.0.4_x64.msi")).toBeInTheDocument();

    await user.click(
      await screen.findByRole("button", { name: /publicar ahora/i }),
    );
    expect(api.publishRelease).toHaveBeenCalledWith("p1", "v1.0.4");
  });

  it("lista las compilaciones guardadas y republica una antigua sin recompilar", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishBuild).mockClear();
    vi.mocked(api.publishReleasePreview).mockClear();
    vi.mocked(api.publishRelease).mockClear();
    vi.mocked(api.publishReleasePreview).mockResolvedValueOnce({
      tag: "v1.0.3",
      files: [{ name: "app-1.0.3.exe", size: 2048, generated: false }],
    });
    vi.mocked(api.publishLastVersion).mockResolvedValue({
      version: "v1.0.3",
      source: "GitHub",
      url: "https://github.com/mla/demo/releases/tag/v1.0.3",
    });
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "1.0.4",
      kind: "tauri",
      framework: "Tauri",
      buildCommand: "npm run tauri build",
      isWeb: false,
      requiresSigning: false,
      signingConfigured: false,
      signingCandidates: [],
      lastCompiledVersion: "1.0.4",
      lastCompiledAt: "2026-12-06T19:00:00Z",
      lastCompiledDir: "C:/demo/MlaGIT/1.0.4",
      compiledVersions: [
        {
          version: "1.0.4",
          builtAt: "2026-12-06T19:00:00Z",
          dir: "C:/demo/MlaGIT/1.0.4",
          artifacts: ["app-1.0.4.exe"],
        },
        {
          version: "1.0.3",
          builtAt: "2026-12-01T19:00:00Z",
          dir: "C:/demo/MlaGIT/1.0.3",
          artifacts: ["app-1.0.3.exe", "app-1.0.3.msi"],
        },
      ],
      webProviders: [],
      environment: defaultEnvironment,
    });

    renderPanel();

    await user.click(
      await screen.findByText(/compilaciones guardadas/i),
    );
    expect(await screen.findByText(/app-1\.0\.3\.exe/)).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: /publicar v1\.0\.3/i }),
    );
    expect(api.publishBuild).not.toHaveBeenCalled();
    expect(api.publishReleasePreview).toHaveBeenCalledWith("p1", "v1.0.3");
    expect(
      await screen.findByText(/sin recompilarla ni crear un commit/i),
    ).toBeInTheDocument();

    await user.click(
      await screen.findByRole("button", { name: /publicar ahora/i }),
    );
    expect(api.publishRelease).toHaveBeenCalledWith("p1", "v1.0.3");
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
      compiledVersions: [],
      environment: defaultEnvironment,
    });

    renderPanel();

    expect(
      await screen.findByText(/firma de actualizaciones/i),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /compilar y publicar v0\.2\.0/i }),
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
      compiledVersions: [],
      webProviders: [],
      environment: defaultEnvironment,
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

    await user.click(await screen.findByText(/detalles técnicos/i));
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

  it("muestra el badge y el panel de entorno con comandos y avisos", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "1.0.0",
      kind: "next",
      framework: "Next.js",
      buildCommand: "pnpm build",
      devCommand: "pnpm dev",
      devUrl: "http://localhost:3000",
      isWeb: true,
      requiresSigning: false,
      signingConfigured: false,
      signingCandidates: [],
      lastCompiledVersion: null,
      lastCompiledAt: null,
      lastCompiledDir: null,
      compiledVersions: [],
      webProviders: ["vercel"],
      environment: {
        runtime: "node",
        version: "22.12.0",
        systemVersion: "20.18.0",
        versionMismatch:
          "El sistema tiene Node 20.18.0, pero el proyecto espera 22.12.0.",
        packageManager: "pnpm@10.4.1",
        commands: {
          dev: "pnpm dev",
          build: "pnpm build",
          test: "pnpm test",
        },
        env: { NODE_ENV: "development" },
        port: 3000,
        autoPort: true,
        manifestPath: "C:/demo/mlagit.env.json",
        manifestError: null,
        source: "manifest",
      },
    });

    renderPanel();

    const badges = await screen.findAllByText(/Node 20\.18\.0 · pnpm@10\.4\.1/);
    expect(badges.length).toBeGreaterThanOrEqual(1);

    await user.click(screen.getByText(/^Entorno$/));

    expect(
      screen.getByText(/El sistema tiene Node 20\.18\.0, pero el proyecto espera 22\.12\.0\./),
    ).toBeInTheDocument();
    expect(screen.getByText("pnpm dev")).toBeInTheDocument();
    expect(screen.getByText("pnpm build")).toBeInTheDocument();
    expect(screen.getByText("pnpm test")).toBeInTheDocument();
    expect(screen.getByText("NODE_ENV=")).toBeInTheDocument();

    vi.mocked(api.envRun).mockResolvedValue({
      running: true,
      action: "test",
      command: "pnpm test",
      pid: 777,
      logPath: "C:/demo/MlaGIT/logs/test.log",
      port: null,
      startedAt: "2026-12-06T19:00:00Z",
      runtime: "node",
      runtimeVersion: "22.12.0",
    });
    vi.mocked(api.openProjectPath).mockResolvedValue(null);
    await user.click(screen.getByRole("button", { name: /ejecutar test/i }));
    expect(api.envRun).toHaveBeenCalledWith("p1", "test");
  });
});
