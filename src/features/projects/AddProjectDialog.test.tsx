import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { AddProjectDialog } from "./AddProjectDialog";
import { api } from "@/lib/api";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

vi.mock("@/lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/api")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      addLocal: vi.fn(),
      clone: vi.fn(),
    },
  };
});

const project = {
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

describe("AddProjectDialog", () => {
  beforeEach(() => {
    vi.mocked(api.addLocal).mockReset();
    vi.mocked(api.clone).mockReset();
  });

  it("muestra un error si la ruta está vacía", async () => {
    const user = userEvent.setup();
    render(
      <AddProjectDialog open onOpenChange={vi.fn()} onAdded={vi.fn()} />,
    );

    await user.click(screen.getByRole("button", { name: /añadir proyecto/i }));

    expect(screen.getByRole("alert")).toHaveTextContent(
      /la ruta es obligatoria/i,
    );
    expect(api.addLocal).not.toHaveBeenCalled();
  });

  it("añade una carpeta local y notifica al padre", async () => {
    const user = userEvent.setup();
    const onAdded = vi.fn();
    const onOpenChange = vi.fn();
    vi.mocked(api.addLocal).mockResolvedValue({
      project,
      detections: [],
    });

    render(
      <AddProjectDialog
        open
        onOpenChange={onOpenChange}
        onAdded={onAdded}
      />,
    );

    await user.type(
      screen.getByLabelText(/^carpeta$/i),
      "C:/proyectos/demo",
    );
    await user.click(screen.getByRole("button", { name: /añadir proyecto/i }));

    expect(api.addLocal).toHaveBeenCalledWith("C:/proyectos/demo", false);
    expect(onAdded).toHaveBeenCalledWith(project);
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("valida el formato del repositorio al clonar", async () => {
    const user = userEvent.setup();
    render(
      <AddProjectDialog open onOpenChange={vi.fn()} onAdded={vi.fn()} />,
    );

    await user.click(screen.getByRole("tab", { name: /clonar de github/i }));
    await user.type(screen.getByLabelText(/^repositorio$/i), "sin-slash");
    await user.click(screen.getByRole("button", { name: /clonar y añadir/i }));

    expect(screen.getByRole("alert")).toHaveTextContent(/owner\/repo/i);
    expect(api.clone).not.toHaveBeenCalled();
  });
});
