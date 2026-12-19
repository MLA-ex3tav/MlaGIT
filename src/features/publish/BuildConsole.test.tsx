import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { api } from "@/lib/api";

import { BuildConsole } from "./BuildConsole";
import { useProjectTasksStore } from "./project-tasks-store";

vi.mock("./TerminalView", () => ({
  default: () => <div data-testid="terminal-view" />,
}));

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      openProjectPath: vi.fn().mockResolvedValue(null),
      terminalClose: vi.fn().mockResolvedValue(null),
    },
  };
});

describe("BuildConsole", () => {
  beforeEach(() => {
    useProjectTasksStore.getState().reset();
    vi.clearAllMocks();
  });

  it("muestra la salida de compilación como terminal inferior", async () => {
    const user = userEvent.setup();
    useProjectTasksStore.getState().patch("p1", () => ({
      active: null,
      badge: null,
      dock: null,
      lines: [],
      buildResult: {
        success: true,
        command: "npm run tauri build",
        output: "BUILD SUCCESSFUL in 1m 15s\n415 actionable tasks",
        durationMs: 98800,
        exitCode: 0,
        artifacts: ["C:/demo/MlaGIT/1.0.7/Fica-1.0.7.apk"],
        artifactsDir: "C:/demo/MlaGIT/1.0.7",
      },
      lastBuiltVersion: "1.0.7",
      release: null,
      publishedTag: null,
      deployResult: null,
      deploySubmittedAt: 0,
      pendingPublish: null,
    }));
    useProjectTasksStore.getState().openConsole("p1", "FicaAPP");

    render(<BuildConsole />);
    const panel = screen.getByRole("region", {
      name: "Consola de compilación",
    });
    expect(panel).toHaveTextContent("FicaAPP");
    expect(panel).toHaveTextContent("Compilación completada");
    expect(panel).toHaveTextContent("98.8s");
    expect(panel).toHaveTextContent("exit 0");
    expect(panel).toHaveTextContent("BUILD SUCCESSFUL in 1m 15s");
    expect(panel).toHaveTextContent("Fica-1.0.7.apk");
    expect(panel).toHaveTextContent("C:/demo/MlaGIT/1.0.7");

    await user.click(
      within(panel).getByRole("button", { name: /abrir carpeta/i }),
    );
    expect(api.openProjectPath).toHaveBeenCalledWith(
      "p1",
      "C:/demo/MlaGIT/1.0.7",
    );

    await user.click(
      within(panel).getByRole("button", { name: "Cerrar consola" }),
    );
    expect(
      screen.queryByRole("region", { name: "Consola de compilación" }),
    ).not.toBeInTheDocument();
  });

  it("muestra el progreso en vivo en la pestaña Compilación", () => {
    useProjectTasksStore.setState({
      tasks: {
        p1: {
          active: {
            kind: "build",
            label: "Compilando v1.0.8",
            stage: "Compilando Rust (32)…",
            detail: null,
            percent: 62,
            startedAt: Date.now(),
          },
          badge: { status: "running", label: "Compilando v1.0.8" },
          dock: null,
          lines: [
            "Preparando versión y entorno.",
            "Compilando Rust (32)… · Compiling tauri v2.13.0",
          ],
          buildResult: null,
          lastBuiltVersion: null,
          release: null,
          publishedTag: null,
          deployResult: null,
          deploySubmittedAt: 0,
          pendingPublish: null,
        },
      },
      console: {
        open: true,
        projectId: "p1",
        projectName: "FicaAPP",
        tab: "output",
      },
    });

    render(<BuildConsole />);
    const panel = screen.getByRole("region", {
      name: "Consola de compilación",
    });
    expect(panel).toHaveTextContent("Compilando v1.0.8 · 62%");
    expect(panel).toHaveTextContent("Compiling tauri v2.13.0");
    expect(panel).toHaveTextContent("62%");
  });

  it("cambia a la pestaña Terminal y permite reiniciar la sesión", async () => {
    const user = userEvent.setup();
    useProjectTasksStore.getState().openConsole("p1", "FicaAPP", "output");

    render(<BuildConsole />);
    expect(screen.queryByTestId("terminal-view")).not.toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: "Terminal" }));
    expect(useProjectTasksStore.getState().console.tab).toBe("terminal");
    expect(await screen.findByTestId("terminal-view")).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Reiniciar terminal" }),
    );
    expect(api.terminalClose).toHaveBeenCalledWith("p1");

    await user.click(screen.getByRole("tab", { name: /compilaci/i }));
    expect(useProjectTasksStore.getState().console.tab).toBe("output");
  });
});
