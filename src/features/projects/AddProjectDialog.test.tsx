import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";

import {
  AddProjectDialog,
  defaultRepoName,
  githubRepoFolder,
} from "./AddProjectDialog";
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
      githubCreateRepoForProject: vi.fn(),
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
    vi.mocked(api.githubCreateRepoForProject).mockReset();
    vi.mocked(openDialog).mockReset();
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

  it("ofrece crear el repositorio de GitHub al añadir un proyecto sin GitHub", async () => {
    const user = userEvent.setup();
    const onAdded = vi.fn();
    const onOpenChange = vi.fn();
    const noGithub = {
      ...project,
      name: "Mi Proyecto",
      githubOwner: null,
      githubRepo: null,
      remoteUrl: null,
    };
    const linked = {
      ...noGithub,
      githubOwner: "mla",
      githubRepo: "Mi-Proyecto",
      remoteUrl: "https://github.com/mla/Mi-Proyecto.git",
    };
    vi.mocked(api.addLocal).mockResolvedValue({
      project: noGithub,
      detections: [],
    });
    vi.mocked(api.githubCreateRepoForProject).mockResolvedValue(linked);

    render(
      <AddProjectDialog
        open
        githubConnected
        onOpenChange={onOpenChange}
        onAdded={onAdded}
      />,
    );

    await user.type(screen.getByLabelText(/^carpeta$/i), "C:/Proyectos/Mi Proyecto");
    await user.click(screen.getByRole("button", { name: /añadir proyecto/i }));

    expect(api.addLocal).toHaveBeenCalledWith("C:/Proyectos/Mi Proyecto", false);
    expect(onAdded).toHaveBeenCalledWith(noGithub);
    expect(onOpenChange).not.toHaveBeenCalled();
    expect(
      await screen.findByRole("dialog", { name: /crear repositorio en github/i }),
    ).toBeInTheDocument();
    const nameInput = screen.getByLabelText(/nombre del repositorio/i);
    expect(nameInput).toHaveValue("Mi-Proyecto");
    await user.clear(nameInput);
    await user.type(nameInput, "mi-repo");
    await user.click(screen.getByRole("checkbox", { name: /repositorio privado/i }));
    await user.click(
      screen.getByRole("button", { name: /crear repositorio y subir/i }),
    );

    expect(api.githubCreateRepoForProject).toHaveBeenCalledWith(
      "p1",
      "mi-repo",
      false,
    );
    expect(onAdded).toHaveBeenLastCalledWith(linked);
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("permite omitir la creación automática del repositorio", async () => {
    const user = userEvent.setup();
    const onOpenChange = vi.fn();
    const noGithub = { ...project, githubOwner: null, githubRepo: null };
    vi.mocked(api.addLocal).mockResolvedValue({
      project: noGithub,
      detections: [],
    });
    render(
      <AddProjectDialog
        open
        githubConnected
        onOpenChange={onOpenChange}
        onAdded={vi.fn()}
      />,
    );
    await user.type(screen.getByLabelText(/^carpeta$/i), "C:/Proyectos/demo");
    await user.click(screen.getByRole("button", { name: /añadir proyecto/i }));
    await user.click(await screen.findByRole("button", { name: /ahora no/i }));
    expect(api.githubCreateRepoForProject).not.toHaveBeenCalled();
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("indica conectar GitHub si no hay cuenta para crear el repositorio", async () => {
    const user = userEvent.setup();
    const noGithub = { ...project, githubOwner: null, githubRepo: null };
    vi.mocked(api.addLocal).mockResolvedValue({
      project: noGithub,
      detections: [],
    });
    render(
      <AddProjectDialog
        open
        githubConnected={false}
        onOpenChange={vi.fn()}
        onAdded={vi.fn()}
      />,
    );
    await user.type(screen.getByLabelText(/^carpeta$/i), "C:/Proyectos/demo");
    await user.click(screen.getByRole("button", { name: /añadir proyecto/i }));
    expect(
      await screen.findByText(/conecta tu cuenta de github en ajustes/i),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /crear repositorio y subir/i }),
    ).toBeDisabled();
  });

  it("normaliza el nombre de repositorio sugerido", () => {
    expect(defaultRepoName("Mi Proyecto Web")).toBe("Mi-Proyecto-Web");
    expect(defaultRepoName("  ")).toBe("proyecto");
  });

  it("valida que se pegue un enlace de GitHub", async () => {
    const user = userEvent.setup();
    render(
      <AddProjectDialog open onOpenChange={vi.fn()} onAdded={vi.fn()} />,
    );

    await user.click(screen.getByRole("tab", { name: /desde github/i }));
    await user.type(screen.getByLabelText(/enlace de github/i), "sin-slash");
    await user.click(screen.getByRole("button", { name: /descargar y añadir/i }));

    expect(screen.getByRole("alert")).toHaveTextContent(/enlace de github válido/i);
    expect(api.clone).not.toHaveBeenCalled();
    expect(openDialog).not.toHaveBeenCalled();
  });

  it("descarga un proyecto desde el enlace pidiendo dónde guardarlo", async () => {
    const user = userEvent.setup();
    const onAdded = vi.fn();
    const onOpenChange = vi.fn();
    vi.mocked(openDialog).mockResolvedValue("D:/Proyectos");
    vi.mocked(api.clone).mockResolvedValue({ project, detections: [] });

    render(
      <AddProjectDialog open onOpenChange={onOpenChange} onAdded={onAdded} />,
    );

    await user.click(screen.getByRole("tab", { name: /desde github/i }));
    await user.type(
      screen.getByLabelText(/enlace de github/i),
      "https://github.com/mla/demo/tree/main",
    );
    await user.click(screen.getByRole("button", { name: /descargar y añadir/i }));

    expect(openDialog).toHaveBeenCalledWith(
      expect.objectContaining({ directory: true, multiple: false }),
    );
    await waitFor(() =>
      expect(api.clone).toHaveBeenCalledWith(
        "https://github.com/mla/demo/tree/main",
        "D:/Proyectos/demo",
      ),
    );
    expect(onAdded).toHaveBeenCalledWith(project);
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("muestra la ruta final al elegir la carpeta de descarga", async () => {
    const user = userEvent.setup();
    vi.mocked(openDialog).mockResolvedValue("C:\\Proyectos");
    vi.mocked(api.clone).mockResolvedValue({ project, detections: [] });

    render(
      <AddProjectDialog open onOpenChange={vi.fn()} onAdded={vi.fn()} />,
    );

    await user.click(screen.getByRole("tab", { name: /desde github/i }));
    await user.type(
      screen.getByLabelText(/enlace de github/i),
      "https://github.com/mla/demo.git",
    );
    await user.click(
      screen.getByRole("button", { name: /elegir dónde descargar/i }),
    );

    expect(await screen.findByText("C:\\Proyectos\\demo")).toBeInTheDocument();
    expect(screen.getByLabelText(/carpeta donde descargar/i)).toHaveValue(
      "C:\\Proyectos",
    );
    await user.click(screen.getByRole("button", { name: /descargar y añadir/i }));
    await waitFor(() =>
      expect(api.clone).toHaveBeenCalledWith(
        "https://github.com/mla/demo.git",
        "C:\\Proyectos\\demo",
      ),
    );
  });

  it("no descarga si se cancela el selector de carpeta", async () => {
    const user = userEvent.setup();
    vi.mocked(openDialog).mockResolvedValue(null);
    render(
      <AddProjectDialog open onOpenChange={vi.fn()} onAdded={vi.fn()} />,
    );

    await user.click(screen.getByRole("tab", { name: /desde github/i }));
    await user.type(
      screen.getByLabelText(/enlace de github/i),
      "mla/demo",
    );
    await user.click(screen.getByRole("button", { name: /descargar y añadir/i }));

    expect(openDialog).toHaveBeenCalledTimes(1);
    expect(api.clone).not.toHaveBeenCalled();
  });

  it("extrae el nombre de carpeta de los enlaces de GitHub", () => {
    expect(githubRepoFolder("https://github.com/mla/demo")).toBe("demo");
    expect(githubRepoFolder("https://github.com/mla/demo.git")).toBe("demo");
    expect(githubRepoFolder("https://github.com/mla/demo/tree/main")).toBe("demo");
    expect(githubRepoFolder("git@github.com:mla/demo.git")).toBe("demo");
    expect(githubRepoFolder("mla/demo")).toBe("demo");
    expect(githubRepoFolder("https://gitlab.com/mla/demo")).toBeNull();
    expect(githubRepoFolder("sin-slash")).toBeNull();
  });
});
