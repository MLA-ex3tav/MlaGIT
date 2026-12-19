import { beforeEach, describe, expect, it, vi } from "vitest";
import { QueryClient } from "@tanstack/react-query";
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { api } from "@/lib/api";
import type {
  BuildResult,
  DependencyReport,
  Project,
  PublishedRelease,
} from "@/lib/bindings";

import { DependencyDock } from "./DependencyDock";
import { useDependencyJobsStore } from "./dependency-jobs-store";
import { useProjectTasksStore } from "./project-tasks-store";

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => undefined),
}));

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      updateProjectDependency: vi.fn(),
      updateAllProjectDependencies: vi.fn(),
      publishBuild: vi.fn(),
      publishRelease: vi.fn(),
      cancelOperation: vi.fn(),
    },
  };
});

const report = {
  manager: "npm",
  entries: [],
  checked: true,
  checkError: null,
} as DependencyReport;

describe("DependencyDock", () => {
  beforeEach(() => {
    useDependencyJobsStore.getState().reset();
    useProjectTasksStore.getState().reset();
    vi.clearAllMocks();
  });

  it("muestra el progreso en segundo plano en un panel inferior expandible", async () => {
    const user = userEvent.setup();
    let resolveUpdate!: (value: DependencyReport) => void;
    vi.mocked(api.updateAllProjectDependencies).mockReturnValue(
      new Promise((resolve) => {
        resolveUpdate = resolve;
      }),
    );
    const queryClient = new QueryClient();
    let jobPromise!: Promise<void>;

    await act(async () => {
      jobPromise = useDependencyJobsStore.getState().runUpdateAll({
        projectId: "p1",
        projectName: "Demo",
        queryClient,
        planned: [
          { name: "vite", version: "6.1.0" },
          { name: "react", version: "19.1.1" },
        ],
      });
    });

    render(<DependencyDock />);
    const dock = screen.getByRole("region", {
      name: "Actualizaciones de dependencias",
    });
    expect(dock).toHaveTextContent("Demo");
    expect(dock).toHaveTextContent("0%");
    expect(within(dock).queryByText("vite")).not.toBeInTheDocument();

    act(() => {
      useDependencyJobsStore.getState().applyProgress({
        projectId: "p1",
        percent: 45,
        phase: "installing",
        total: 2,
        completed: 0,
        currentPackage: "vite",
        items: [
          {
            name: "vite",
            version: "6.1.0",
            status: "downloading",
            percent: 90,
            detail: "Descargando",
          },
          {
            name: "react",
            version: "19.1.1",
            status: "pending",
            percent: 0,
            detail: "En espera",
          },
        ],
      });
    });
    expect(dock).toHaveTextContent("45%");
    expect(dock).toHaveTextContent("Actualizando vite (1/2)");

    await user.click(
      screen.getByRole("button", { name: "Mostrar detalle" }),
    );
    expect(await screen.findByText(/Descargando · 90%/)).toBeInTheDocument();
    expect(within(dock).getByText(/react/)).toBeInTheDocument();

    await act(async () => {
      resolveUpdate(report);
      await jobPromise;
    });
    expect(dock).toHaveTextContent("Dependencias actualizadas");
    expect(dock).toHaveTextContent("100%");

    await user.click(
      screen.getByRole("button", { name: "Ocultar detalle" }),
    );
    expect(within(dock).queryByText(/Descargando/)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Descartar" }));
    expect(
      screen.queryByRole("region", {
        name: "Actualizaciones de dependencias",
      }),
    ).not.toBeInTheDocument();
  });

  it("la compilaci?n se muestra en la consola inferior y no se duplica en el dock", async () => {
    let resolveBuild!: (value: BuildResult) => void;
    vi.mocked(api.publishBuild).mockReturnValue(
      new Promise((resolve) => {
        resolveBuild = resolve;
      }),
    );
    const queryClient = new QueryClient();
    const project: Project = {
      id: "p2",
      name: "FicaAPP",
      path: "C:/FicaAPP",
      remoteUrl: null,
      defaultBranch: "main",
      githubOwner: "mla",
      githubRepo: "fica",
      createdAt: "2026-12-06T00:00:00Z",
      lastOpenedAt: null,
    };

    let buildPromise!: Promise<void>;
    await act(async () => {
      buildPromise = useProjectTasksStore.getState().runBuild({
        project,
        target: "1.0.7",
        publishAfter: false,
        buildCommand: "npm run tauri build",
        infoVersion: "1.0.6",
        tagPrefix: "v",
        queryClient,
      });
    });

    expect(useProjectTasksStore.getState().console).toMatchObject({
      open: true,
      projectId: "p2",
      tab: "output",
    });
    expect(useProjectTasksStore.getState().tasks.p2.dock).toBeNull();

    act(() => {
      useProjectTasksStore.getState().applyPublishProgress({
        projectId: "p2",
        kind: "build",
        percent: 62,
        stage: "Compilando Rust (32)?",
        detail: "Compiling tauri v2.13.0",
      });
    });
    expect(useProjectTasksStore.getState().tasks.p2.lines.join("\n")).toContain(
      "Compiling tauri v2.13.0",
    );

    render(<DependencyDock />);
    expect(
      screen.queryByRole("region", {
        name: "Actualizaciones de dependencias",
      }),
    ).not.toBeInTheDocument();

    await act(async () => {
      resolveBuild({
        success: true,
        exitCode: 0,
        durationMs: 12000,
        command: "npm run tauri build",
        output: "ok",
        artifacts: [],
        artifactsDir: null,
      });
      await buildPromise;
    });
    expect(useProjectTasksStore.getState().tasks.p2.buildResult?.output).toBe(
      "ok",
    );
    expect(useProjectTasksStore.getState().tasks.p2.dock).toBeNull();
  });

  it("muestra el porcentaje al publicar una release y permite cancelar desde el dock", async () => {
    const user = userEvent.setup();
    let rejectRelease!: (reason?: unknown) => void;
    vi.mocked(api.publishRelease).mockReturnValue(
      new Promise<PublishedRelease>((_, reject) => {
        rejectRelease = reject;
      }),
    );
    vi.mocked(api.cancelOperation).mockImplementationOnce(async () => {
      rejectRelease({
        code: "OPERATION_CANCELED",
        message: "Operación detenida",
        retryable: false,
      });
      return true;
    });
    const queryClient = new QueryClient();
    const project: Project = {
      id: "p3",
      name: "FicaAPP",
      path: "C:/FicaAPP",
      remoteUrl: null,
      defaultBranch: "main",
      githubOwner: "mla",
      githubRepo: "fica",
      createdAt: "2026-12-06T00:00:00Z",
      lastOpenedAt: null,
    };

    let releasePromise!: Promise<void>;
    await act(async () => {
      releasePromise = useProjectTasksStore.getState().runRelease({
        project,
        tag: "v1.0.8",
        queryClient,
      });
    });

    render(<DependencyDock />);
    const dock = screen.getByRole("region", {
      name: "Actualizaciones de dependencias",
    });
    expect(dock).toHaveTextContent("Publicando v1.0.8");
    expect(dock).toHaveTextContent("4%");

    act(() => {
      useProjectTasksStore.getState().applyPublishProgress({
        projectId: "p3",
        kind: "release",
        percent: 58,
        stage: "Subiendo app.exe (1/2)…",
        detail: "app.exe",
      });
    });
    expect(dock).toHaveTextContent("58%");
    expect(dock).toHaveTextContent("Subiendo app.exe (1/2)…");

    await user.click(screen.getByRole("button", { name: "Cancelar subida" }));
    expect(api.cancelOperation).toHaveBeenCalledWith("p3", "uploadRelease");

    await act(async () => {
      await releasePromise;
    });
    expect(
      screen.queryByRole("region", {
        name: "Actualizaciones de dependencias",
      }),
    ).not.toBeInTheDocument();
  });
});
