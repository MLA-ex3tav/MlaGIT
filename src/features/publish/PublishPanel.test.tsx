import { beforeEach, describe, expect, it, vi } from "vitest";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { api } from "@/lib/api";
import type { BuildInfo, EnvironmentInfo, Project } from "@/lib/bindings";

import { DependencyDock } from "./DependencyDock";
import { useDependencyJobsStore } from "./dependency-jobs-store";
import { PublishPanel } from "./PublishPanel";
import { usePreviewStore } from "./preview-store";
import { useProjectTasksStore } from "./project-tasks-store";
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
      projectDependencies: vi.fn(),
      updateProjectDependency: vi.fn(),
      updateAllProjectDependencies: vi.fn(),
      publishDevStatus: vi.fn(),
      publishDevRun: vi.fn(),
      publishDevStop: vi.fn(),
      publishWebPreview: vi.fn(),
      previewTouchCursor: vi.fn().mockResolvedValue(null),
      previewRoundCorners: vi.fn().mockResolvedValue(null),
      previewClearCache: vi.fn().mockResolvedValue(null),
      previewDiagnostics: vi.fn().mockResolvedValue([]),
      previewCapture: vi
        .fn()
        .mockResolvedValue({ path: "C:/demo/MlaGIT/captures/preview.png", pngBase64: "" }),
      openProjectPath: vi.fn().mockResolvedValue(null),
      webPreflight: vi.fn(),
      projectEnvReport: vi.fn().mockResolvedValue({
        files: [],
        variables: [],
        missing: [],
        extra: [],
      }),
      projectEnvCompare: vi.fn().mockResolvedValue([]),
      providersDeploys: vi.fn().mockResolvedValue([]),
      providersDeployHistory: vi.fn().mockResolvedValue([]),
      cancelOperation: vi.fn(),
      cancelDeployment: vi.fn(),
      webCheckpoints: vi.fn().mockResolvedValue([]),
      saveWebCheckpoint: vi.fn(),
      restoreWebCheckpoint: vi.fn(),
      envRun: vi.fn(),
      gitInit: vi.fn(),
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

const multiTargetInfo: BuildInfo = {
  version: "0.2.0",
  kind: "tauri",
  framework: "Tauri",
  buildCommand: "npm run tauri build",
  devCommand: "npm run tauri dev",
  devUrl: "http://localhost:1420",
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
  targets: [
    {
      kind: "tauri",
      framework: "Tauri",
      buildCommand: "npm run tauri build",
      devCommand: "npm run tauri dev",
      devUrl: "http://localhost:1420",
      isWeb: false,
      requiresSigning: false,
    },
    {
      kind: "electron",
      framework: "Electron",
      buildCommand: "npm run electron:build",
      devCommand: "npm run electron:dev",
      devUrl: null,
      isWeb: false,
      requiresSigning: false,
    },
  ],
};

function renderPanel(projectOverride: Project = project) {
  return render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <PublishPanel project={projectOverride} />
      <DependencyDock />
    </QueryClientProvider>,
  );
}

describe("PublishPanel", () => {
  beforeEach(() => {
    usePreviewStore.getState().close();
    useProjectTasksStore.getState().reset();
    useDependencyJobsStore.getState().reset();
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

  it("permite inicializar Git más tarde en una carpeta que no era repositorio", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "0.1.0",
      kind: "tauri",
      framework: "Tauri",
      buildCommand: "npm run tauri build",
      isWeb: false,
      requiresSigning: false,
      signingConfigured: false,
      signingCandidates: [],
      compiledVersions: [],
      webProviders: [],
      environment: defaultEnvironment,
    });
    vi.mocked(api.gitInit).mockResolvedValue({
      ...project,
      githubOwner: null,
      githubRepo: null,
      isGitRepo: true,
    });
    renderPanel({ ...project, isGitRepo: false });

    expect(
      await screen.findByText(/no es un repositorio git/i),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: /inicializar repositorio git/i }),
    );
    await waitFor(() => expect(api.gitInit).toHaveBeenCalledWith("p1"));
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

  it("permite cancelar el inicio de un despliegue y los despliegues activos del historial", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue({
      kind: "vite", framework: "Vite", isWeb: true,
      requiresSigning: false, signingConfigured: false, signingCandidates: [],
      compiledVersions: [], webProviders: ["vercel"], environment: defaultEnvironment,
    });
    vi.mocked(api.providersDeployHistory).mockResolvedValueOnce([{
      provider: "netlify", externalLabel: "demo", webUrl: null, state: "queued",
      deployUrl: null, cancelId: "deploy_1", commitSha: null, commitMessage: null,
      createdAt: null, checkedAt: null, configured: true, error: null,
    }]);
    vi.mocked(api.cancelDeployment).mockResolvedValueOnce(null);
    vi.mocked(api.providersDeploy).mockImplementationOnce(() => new Promise(() => {}));
    vi.mocked(api.cancelOperation).mockResolvedValueOnce(true);
    renderPanel();

    await user.click(await screen.findByRole("button", { name: "Cancelar despliegue · Netlify" }));
    expect(api.cancelDeployment).toHaveBeenCalledWith("p1", "netlify", "deploy_1");
    await user.click(await screen.findByRole("button", { name: "Desplegar en Vercel" }));
    await user.click(await screen.findByRole("button", { name: "Cancelar despliegue" }));
    expect(api.cancelOperation).toHaveBeenCalledWith("p1", "triggerDeploy");
  });

  it("muestra lo instalado y pide confirmación antes de cambiar el rango de Vite", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue({
      kind: "vite", framework: "Vite", isWeb: true, requiresSigning: false,
      signingConfigured: false, signingCandidates: [], compiledVersions: [],
      webProviders: [], environment: defaultEnvironment,
    });
    const dependency = {
      name: "vite", manifest: "package.json", group: "devDependencies", declared: "^6.0.0",
      current: "6.0.0", compatible: "6.1.0", latest: "7.0.0", updateSupported: true,
    };
    const report = { manager: "npm", entries: [dependency], checked: true, checkError: null };
    vi.mocked(api.projectDependencies).mockResolvedValueOnce(report);
    vi.mocked(api.updateProjectDependency).mockResolvedValueOnce({
      ...report, entries: [{ ...dependency, current: "7.0.0", compatible: null, latest: null }],
    });
    renderPanel();

    await user.click(await screen.findByText("Dependencias del proyecto"));
    expect(await screen.findByText("6.1.0")).toBeInTheDocument();
    expect(screen.getByText("7.0.0")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Cambiar rango de vite" }));
    expect(api.updateProjectDependency).not.toHaveBeenCalled();
    const dialog = screen.getByRole("dialog", { name: "Actualizar vite a 7.0.0" });
    await user.click(within(dialog).getByRole("button", { name: "Actualizar" }));
    expect(api.updateProjectDependency).toHaveBeenCalledWith("p1", "vite", "7.0.0", true);
  });

  it("actualiza todas las dependencias desactualizadas con confirmación", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue({
      kind: "vite", framework: "Vite", isWeb: true, requiresSigning: false,
      signingConfigured: false, signingCandidates: [], compiledVersions: [],
      webProviders: [], environment: defaultEnvironment,
    });
    const vite = {
      name: "vite", manifest: "package.json", group: "devDependencies", declared: "^6.0.0",
      current: "6.0.0", compatible: "6.1.0", latest: "7.0.0", updateSupported: true,
    };
    const react = {
      name: "react", manifest: "package.json", group: "dependencies", declared: "^19.0.0",
      current: "19.0.0", compatible: "19.1.1", latest: "19.1.1", updateSupported: true,
    };
    const report = { manager: "npm", entries: [vite, react], checked: true, checkError: null };
    vi.mocked(api.projectDependencies).mockResolvedValueOnce(report);
    vi.mocked(api.updateAllProjectDependencies).mockResolvedValueOnce({
      ...report,
      entries: [
        { ...vite, current: "6.1.0", compatible: null, latest: null },
        { ...react, current: "19.1.1", compatible: null, latest: null },
      ],
    });
    renderPanel();

    await user.click(await screen.findByText("Dependencias del proyecto"));
    await user.click(
      await screen.findByRole("button", { name: "Actualizar todo (2)" }),
    );
    expect(api.updateAllProjectDependencies).not.toHaveBeenCalled();
    const dialog = screen.getByRole("dialog", {
      name: "Actualizar 2 dependencias",
    });
    await user.click(
      within(dialog).getByRole("button", { name: "Actualizar todo" }),
    );
    expect(api.updateAllProjectDependencies).toHaveBeenCalledWith("p1");
  });

  it("ordena primero las actualizaciones críticas y las marca", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue({
      kind: "vite", framework: "Vite", isWeb: true, requiresSigning: false,
      signingConfigured: false, signingCandidates: [], compiledVersions: [],
      webProviders: [], environment: defaultEnvironment,
    });
    const firebase = {
      name: "firebase", manifest: "package.json", group: "dependencies", declared: "^12.17.0",
      current: "12.17.0", compatible: "12.19.0", latest: "13.5.0", updateSupported: true,
    };
    const react = {
      name: "react", manifest: "package.json", group: "dependencies", declared: "^19.0.0",
      current: "19.0.0", compatible: "19.1.1", latest: "19.1.1", updateSupported: true,
    };
    vi.mocked(api.projectDependencies).mockResolvedValueOnce({
      manager: "npm", entries: [react, firebase], checked: true, checkError: null,
    });
    renderPanel();

    await user.click(await screen.findByText("Dependencias del proyecto"));
    expect(await screen.findByText("13.5.0")).toBeInTheDocument();
    expect(screen.getAllByText("Crítico")).toHaveLength(1);
    const rows = within(screen.getByRole("table")).getAllByRole("row").slice(1);
    expect(rows[0]).toHaveTextContent("firebase");
    expect(rows[1]).toHaveTextContent("react");
  });

  it("en web no ofrece testear: abre el visor sin empaquetar", async () => {
    const user = userEvent.setup();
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

    expect(
      await screen.findByRole("button", { name: /ver web/i }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /^testear$/i }),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /ver web/i }));
    expect(api.publishWebPreview).toHaveBeenCalledWith("p1");
    expect(usePreviewStore.getState()).toMatchObject({
      projectId: "p1",
      url: "http://localhost:3000",
    });
  });

  it("guarda una versión de la web y pide confirmar antes de restaurarla", async () => {
    const user = userEvent.setup();
    const saved = { id: "snapshot-1", createdAt: "2026-12-13T12:00:00Z", automatic: false };
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "1.2.3",
      kind: "vite",
      framework: "Vite",
      buildCommand: "npm run build",
      isWeb: true,
      requiresSigning: false,
      signingConfigured: false,
      signingCandidates: [],
      compiledVersions: [],
      webProviders: [],
      environment: defaultEnvironment,
    });
    vi.mocked(api.saveWebCheckpoint).mockResolvedValueOnce(saved);
    vi.mocked(api.webCheckpoints).mockResolvedValueOnce([saved]);
    vi.mocked(api.restoreWebCheckpoint).mockResolvedValueOnce(null);
    renderPanel();

    await user.click(await screen.findByRole("button", { name: "Guardar versión local" }));
    expect(api.saveWebCheckpoint).toHaveBeenCalledWith("p1");
    await user.click(screen.getByRole("button", { name: "Versiones locales" }));
    const history = await screen.findByRole("dialog", { name: "Versiones locales" });
    await user.click(await within(history).findByRole("button", { name: "Restaurar" }));
    expect(api.restoreWebCheckpoint).not.toHaveBeenCalled();

    const confirm = await screen.findByRole("dialog", { name: "Restaurar versión local" });
    await user.click(within(confirm).getByRole("button", { name: "Restaurar" }));
    expect(api.restoreWebCheckpoint).toHaveBeenCalledWith("p1", saved.id);
  });

  it("en proyectos móviles no ofrece testear", async () => {
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "1.0.0",
      kind: "expo",
      framework: "Expo",
      buildCommand: "npx expo export",
      devCommand: "npx expo start",
      isWeb: false,
      requiresSigning: false,
      signingConfigured: false,
      signingCandidates: [],
      lastCompiledVersion: null,
      lastCompiledAt: null,
      lastCompiledDir: null,
      compiledVersions: [],
      webProviders: [],
      environment: defaultEnvironment,
    });

    renderPanel();

    expect(
      await screen.findByRole("button", { name: /^compilar v1\.0\.0$/i }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /^testear$/i }),
    ).not.toBeInTheDocument();
  });

  it("comprueba el build y compara claves de producción en un proyecto web", async () => {
    const user = userEvent.setup();
    vi.mocked(api.webPreflight).mockResolvedValue({
      ok: true,
      clean: true,
      branch: "main",
      ahead: 0,
      behind: 0,
      steps: [
        {
          name: "Build",
          command: "npm run build",
          ok: true,
          durationMs: 1200,
          output: "ok",
        },
      ],
    });
    vi.mocked(api.projectEnvCompare).mockResolvedValue([{
      provider: "vercel",
      onlyLocal: ["DATABASE_URL"],
      onlyRemote: ["PUBLIC_SITE_URL"],
      error: null,
    }]);
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "1.2.3",
      kind: "next",
      framework: "Next.js",
      buildCommand: "npm run build",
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
      environment: defaultEnvironment,
    });

    renderPanel();

    await user.click(
      await screen.findByRole("button", { name: /^comprobar$/i }),
    );
    expect(api.webPreflight).toHaveBeenCalledWith("p1");
    expect(
      await screen.findByText(/todo listo para desplegar/i),
    ).toBeInTheDocument();
    expect(screen.getByText(/sin cambios pendientes/i)).toBeInTheDocument();

    await user.click(await screen.findByText("Variables de entorno"));
    await user.click(screen.getByRole("button", { name: "Comparar con producción" }));
    expect(api.projectEnvCompare).toHaveBeenCalledWith("p1");
    expect(await screen.findByText("DATABASE_URL")).toBeInTheDocument();
    expect(screen.getByText("PUBLIC_SITE_URL")).toBeInTheDocument();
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
    expect(pane).toHaveClass("h-full");
    expect(pane.style.width).toBe("min(610px, 100%)");
    expect(screen.getByRole("separator", { name: /cambiar ancho del visor/i })).toBeInTheDocument();
    expect(api.previewTouchCursor).toHaveBeenCalledWith(
      expect.stringMatching(/^web-preview-/),
      true,
    );
    expect(api.previewRoundCorners).toHaveBeenCalledWith(
      expect.stringMatching(/^web-preview-/),
      17,
    );

    await user.click(desktop);
    expect(desktop).toHaveAttribute("aria-pressed", "true");
    expect(pane).toHaveClass("w-full", "h-full");
    expect(
      screen.queryByRole("separator", { name: /cambiar ancho del visor/i }),
    ).not.toBeInTheDocument();
    expect(api.previewTouchCursor).toHaveBeenCalledWith(
      expect.stringMatching(/^web-preview-/),
      false,
    );
    expect(api.previewRoundCorners).toHaveBeenCalledWith(
      expect.stringMatching(/^web-preview-/),
      0,
    );

    await user.click(screen.getByRole("button", { name: "Menú del visor" }));
    await user.click(await screen.findByRole("menuitem", { name: /errores del visor/i }));
    expect(
      await screen.findByText(/sin errores de javascript/i),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Menú del visor" }));
    await user.click(await screen.findByRole("menuitem", { name: /capturar visor/i }));
    await waitFor(() => expect(api.previewCapture).toHaveBeenCalled());
    expect(api.previewCapture).toHaveBeenCalledWith(
      "p1",
      expect.any(Number),
      expect.any(Number),
      expect.any(Number),
      expect.any(Number),
    );
    await user.click(await screen.findByRole("button", { name: "Abrir PNG" }));
    expect(api.openProjectPath).toHaveBeenCalledWith("p1", "C:/demo/MlaGIT/captures/preview.png");
  });

  it("recuerda el modo al cerrar el visor y cambiar de proyecto", () => {
    const preview = usePreviewStore.getState();
    for (const mode of ["mobile", "desktop"] as const) {
      preview.open("p1", "http://localhost:3000");
      preview.setMode(mode);
      preview.close();
      preview.open("p2", "http://localhost:4000");
      expect(usePreviewStore.getState().mode).toBe(mode);
      expect(localStorage.getItem("mlagit.preview.mode")).toBe(mode);
    }
  });

  it("agrupa las acciones y solo limpia el visor tras confirmar", async () => {
    const user = userEvent.setup();

    render(
      <QueryClientProvider client={new QueryClient()}>
        <WebPreviewPane project={project} url="http://localhost:3000" />
      </QueryClientProvider>,
    );
    const menu = screen.getByRole("button", { name: "Menú del visor" });
    await user.click(menu);
    expect(await screen.findAllByRole("menuitem")).toHaveLength(5);
    expect(api.previewRoundCorners).toHaveBeenLastCalledWith(
      expect.stringMatching(/^web-preview-/),
      0,
      expect.any(Array),
    );
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    expect(api.previewRoundCorners).toHaveBeenLastCalledWith(
      expect.stringMatching(/^web-preview-/),
      0,
    );
    expect(api.publishDevStop).not.toHaveBeenCalled();
    for (const accepted of [false, true]) {
      await user.click(menu);
      await user.click(await screen.findByRole("menuitem", { name: "Borrar caché y cookies" }));
      const dialog = await screen.findByRole("dialog", { name: /borrar caché y cookies/i });
      await user.click(within(dialog).getByRole("button", {
        name: accepted ? "Borrar y recargar" : "Cancelar",
      }));
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      expect(api.previewClearCache).toHaveBeenCalledTimes(accepted ? 1 : 0);
    }
    expect(api.previewClearCache).toHaveBeenCalledWith(expect.stringMatching(/^web-preview-p1-/));
    await user.click(menu);
    await user.click(await screen.findByRole("menuitem", { name: "Versiones locales" }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
  });

  it("copia un error completo o todos en el orden del visor", async () => {
    const user = userEvent.setup();
    const first = "[red] 404";
    const latest = "[consola] Error de hidratación\n  en App.tsx";
    vi.mocked(api.previewDiagnostics).mockResolvedValueOnce([first, latest]);
    render(
      <QueryClientProvider client={new QueryClient()}>
        <WebPreviewPane project={project} url="http://localhost:3000" />
      </QueryClientProvider>,
    );
    await user.click(screen.getByRole("button", { name: "Menú del visor" }));
    await user.click(await screen.findByRole("menuitem", { name: /errores del visor/i }));
    await user.click(await screen.findByRole("button", { name: "Copiar error 1" }));
    expect(await navigator.clipboard.readText()).toBe(latest);
    await user.click(screen.getByRole("button", { name: "Copiar todo" }));
    expect(await navigator.clipboard.readText()).toBe([latest, first].join("\n\n"));
  });

  it("permite cambiar el ancho del visor móvil arrastrando el borde izquierdo", async () => {
    const user = userEvent.setup();
    usePreviewStore.getState().setMobileWidth(610);
    render(
      <QueryClientProvider client={new QueryClient()}>
        <WebPreviewPane project={project} url="http://localhost:3000" />
      </QueryClientProvider>,
    );

    await user.click(screen.getByRole("button", { name: /móvil/i }));
    const pane = screen.getByRole("region", { name: "Ver web" });
    const handle = screen.getByRole("separator", {
      name: /cambiar ancho del visor/i,
    });
    expect(pane.style.width).toBe("min(610px, 100%)");
    expect(handle).toHaveAttribute("aria-valuenow", "610");

    fireEvent.pointerDown(handle, { clientX: 500, pointerId: 1 });
    fireEvent.pointerMove(handle, { clientX: 380, pointerId: 1 });
    fireEvent.pointerUp(handle, { clientX: 380, pointerId: 1 });
    expect(handle).toHaveAttribute("aria-valuenow", "730");
    expect(pane.style.width).toBe("min(730px, 100%)");

    fireEvent.keyDown(handle, { key: "ArrowRight" });
    expect(handle).toHaveAttribute("aria-valuenow", "706");

    fireEvent.doubleClick(handle);
    expect(handle).toHaveAttribute("aria-valuenow", "610");
  });

  it("al cerrar el visor detiene el servidor de desarrollo en segundo plano", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishDevStop).mockResolvedValue(true);
    usePreviewStore.getState().open("p1", "http://localhost:3000");

    render(
      <QueryClientProvider client={new QueryClient()}>
        <WebPreviewPane project={project} url="http://localhost:3000" />
      </QueryClientProvider>,
    );

    await user.click(screen.getByRole("button", { name: /^cerrar$/i }));
    expect(usePreviewStore.getState().url).toBeNull();
    await waitFor(() =>
      expect(api.publishDevStop).toHaveBeenCalledWith("p1"),
    );
  });

  it("al cerrar el visor con Escape también detiene el servidor", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishDevStop).mockResolvedValue(true);
    usePreviewStore.getState().open("p1", "http://localhost:3000");

    render(
      <QueryClientProvider client={new QueryClient()}>
        <WebPreviewPane project={project} url="http://localhost:3000" />
      </QueryClientProvider>,
    );

    await user.keyboard("{Escape}");
    expect(usePreviewStore.getState().url).toBeNull();
    await waitFor(() =>
      expect(api.publishDevStop).toHaveBeenCalledWith("p1"),
    );
  });

  it("permite cambiar la dirección del visor web", async () => {
    const user = userEvent.setup();
    usePreviewStore.getState().open("p1", "http://localhost:3000");

    render(
      <QueryClientProvider client={new QueryClient()}>
        <WebPreviewPane project={project} url="http://localhost:3000" />
      </QueryClientProvider>,
    );

    const address = screen.getByLabelText(/dirección del visor/i);
    expect(address).toHaveValue("http://localhost:3000");

    await user.clear(address);
    await user.type(address, "localhost:5173");
    await user.click(screen.getByRole("button", { name: /ir a la dirección/i }));
    expect(usePreviewStore.getState().url).toBe("http://localhost:5173");
    expect(address).toHaveValue("http://localhost:5173");

    await user.clear(address);
    await user.type(address, "ftp://archivo.local");
    await user.click(screen.getByRole("button", { name: /ir a la dirección/i }));
    expect(usePreviewStore.getState().url).toBe("http://localhost:5173");
    expect(address).toHaveAttribute("aria-invalid", "true");
  });

  it("pregunta si se quiere Tauri o Electron al testear y compilar", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue(multiTargetInfo);
    renderPanel();

    await user.click(await screen.findByRole("button", { name: /^testear$/i }));
    let chooser = await screen.findByRole("dialog", {
      name: /qué versión quieres testear/i,
    });
    expect(chooser).toHaveTextContent("Tauri");
    expect(chooser).toHaveTextContent("Electron");
    await user.click(within(chooser).getByRole("button", { name: /electron/i }));
    await waitFor(() =>
      expect(api.publishDevRun).toHaveBeenCalledWith("p1", "electron"),
    );

    await user.click(screen.getByRole("button", { name: /^compilar v0\.2\.0$/i }));
    chooser = await screen.findByRole("dialog", {
      name: /qué versión quieres compilar\?/i,
    });
    await user.click(within(chooser).getByRole("button", { name: /tauri/i }));
    expect(
      await screen.findByRole("dialog", { name: /compilar v0\.2\.0/i }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /^compilar ahora$/i }));
    await waitFor(() =>
      expect(api.publishBuild).toHaveBeenCalledWith("p1", "0.2.0", "tauri"),
    );
  });

  it("pregunta si se quiere Tauri o Electron al desplegar en GitHub", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue(multiTargetInfo);
    renderPanel();

    await user.click(
      await screen.findByRole("button", { name: /publicar en github 1\.0\.3/i }),
    );
    const chooser = await screen.findByRole("dialog", {
      name: /qué versión quieres desplegar/i,
    });
    await user.click(within(chooser).getByRole("button", { name: /electron/i }));
    await waitFor(() =>
      expect(api.publishReleasePreview).toHaveBeenCalledWith(
        "p1",
        "1.0.3",
        "electron",
      ),
    );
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
    expect(api.publishBuild).toHaveBeenCalledWith("p1", "0.2.0", null);
    expect(screen.getByDisplayValue("0.2.1")).toBeInTheDocument();
    expect(api.publishReleasePreview).toHaveBeenCalledWith("p1", "0.2.0", null);

    expect(await screen.findByText("latest.json")).toBeInTheDocument();
    await user.click(
      await screen.findByRole("button", { name: /publicar ahora/i }),
    );
    expect(api.publishRelease).toHaveBeenCalledWith("p1", "0.2.0", null);
    expect(await screen.findByText("v0.2.0")).toBeInTheDocument();
    const dock = screen.getByRole("region", {
      name: "Actualizaciones de dependencias",
    });
    expect(dock).toHaveTextContent(/release creada · 1 archivos subidos/i);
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

    expect(api.publishBuild).toHaveBeenCalledWith("p1", "0.2.0", null);
    expect(useProjectTasksStore.getState().console).toMatchObject({
      open: true,
      projectId: "p1",
      projectName: "demo",
      tab: "output",
    });
    expect(useProjectTasksStore.getState().tasks.p1.buildResult?.output).toBe(
      "boom",
    );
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
    expect(api.publishDevRun).toHaveBeenCalledWith("p1", null);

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
    expect(api.publishBuild).toHaveBeenCalledWith("p1", "1.0.4", null);
  });

  it("ofrece publicar en un repositorio nuevo aunque exista un tag local", async () => {
    vi.mocked(api.publishLastVersion).mockResolvedValue({
      version: "v1.0.3",
      source: "tag local",
      url: null,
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

    expect(
      await screen.findByRole("button", {
        name: /publicar en github v?1\.0\.3/i,
      }),
    ).toBeInTheDocument();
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
    const publish = screen.getByRole("button", {
      name: /publicar en github/i,
    });
    expect(publish).toBeDisabled();
    expect(publish.getAttribute("title")).toContain("publicada en GitHub");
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
    expect(api.publishReleasePreview).toHaveBeenCalledWith("p1", "v1.0.4", null);
    expect(await screen.findByText("app_1.0.4_x64.msi")).toBeInTheDocument();

    await user.click(
      await screen.findByRole("button", { name: /publicar ahora/i }),
    );
    expect(api.publishRelease).toHaveBeenCalledWith("p1", "v1.0.4", null);
  });

  it("detiene una subida en curso desde el indicador de progreso", async () => {
    const user = userEvent.setup();
    vi.mocked(api.publishInfo).mockResolvedValue({
      version: "1.0.4", kind: "tauri", framework: "Tauri", isWeb: false,
      lastCompiledVersion: "1.0.4", requiresSigning: false, signingConfigured: false,
      signingCandidates: [], compiledVersions: [], webProviders: [], environment: defaultEnvironment,
    });
    let disconnect: (() => void) | undefined;
    vi.mocked(api.publishRelease).mockImplementationOnce(() => new Promise((_, reject) => {
      disconnect = () => reject({ code: "OPERATION_CANCELED", message: "Operación detenida", retryable: false });
    }));
    vi.mocked(api.cancelOperation).mockImplementationOnce(async () => {
      disconnect?.();
      return true;
    });
    renderPanel();

    await user.click(await screen.findByRole("button", { name: /publicar en github 1\.0\.4/i }));
    await user.click(await screen.findByRole("button", { name: /publicar ahora/i }));
    await user.click(await screen.findByRole("button", { name: "Cancelar subida" }));
    expect(api.cancelOperation).toHaveBeenCalledWith("p1", "uploadRelease");
    await waitFor(() => expect(screen.queryByRole("button", { name: "Cancelar subida" })).not.toBeInTheDocument());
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
    expect(api.publishReleasePreview).toHaveBeenCalledWith("p1", "v1.0.3", null);
    expect(
      await screen.findByText(/sin recompilarla ni crear un commit/i),
    ).toBeInTheDocument();

    await user.click(
      await screen.findByRole("button", { name: /publicar ahora/i }),
    );
    expect(api.publishRelease).toHaveBeenCalledWith("p1", "v1.0.3", null);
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
