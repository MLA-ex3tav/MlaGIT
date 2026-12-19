import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type { Project } from "@/lib/bindings";
import { useProjectTasksStore } from "@/features/publish/project-tasks-store";

import { Sidebar } from "./Sidebar";
import { upsertProject } from "./hooks";
import { EmptyState } from "./EmptyState";

const base = {
  remoteUrl: null,
  defaultBranch: "main",
  createdAt: "2026-12-06T00:00:00Z",
  lastOpenedAt: null,
};

describe("Sidebar", () => {
  afterEach(() => {
    useProjectTasksStore.getState().reset();
  });

  it("abre el menú del proyecto sin seleccionarlo y ofrece cambiar o restaurar su icono", async () => {
    const user = userEvent.setup();
    const project = {
      ...base, id: "p1", name: "uno", path: "C:/uno", githubOwner: null, githubRepo: null,
      hasCustomIcon: true,
    };
    const onSelect = vi.fn();
    const onChangeIcon = vi.fn();
    render(<Sidebar projects={[project]} selectedId={null} onSelect={onSelect}
      onAdd={vi.fn()} onOpenSettings={vi.fn()} onChangeIcon={onChangeIcon} />);

    const row = screen.getByRole("button", { name: /uno/i });
    fireEvent.contextMenu(row);
    const menu = await screen.findByRole("menu", { name: "uno" });
    expect(screen.getAllByRole("menu")).toHaveLength(1);
    await user.click(within(menu).getByRole("menuitem", { name: /cambiar icono/i }));
    expect(onChangeIcon).toHaveBeenCalledWith(project);
    expect(onSelect).not.toHaveBeenCalled();

    fireEvent.contextMenu(row);
    await user.click(await screen.findByRole("menuitem", { name: /restaurar icono/i }));
    expect(onChangeIcon).toHaveBeenLastCalledWith(project, true);
  });

  it("lista proyectos y marca el activo", () => {
    render(
      <Sidebar
        projects={[
          { ...base, id: "p1", name: "uno", path: "C:/uno", githubOwner: "mla", githubRepo: "uno" },
          { ...base, id: "p2", name: "dos", path: "C:/dos", githubOwner: "mla", githubRepo: "dos" },
        ]}
        selectedId="p2"
        onSelect={vi.fn()}
        onAdd={vi.fn()}
        onOpenSettings={vi.fn()}
      />,
    );

    expect(screen.getByText("dos").closest("button")).toHaveAttribute(
      "aria-current",
      "true",
    );
    expect(screen.getByText("uno").closest("button")).not.toHaveAttribute(
      "aria-current",
    );
  });

  it("selecciona un proyecto al hacer clic", async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    render(
      <Sidebar
        projects={[
          { ...base, id: "p1", name: "uno", path: "C:/uno", githubOwner: null, githubRepo: null },
        ]}
        selectedId={null}
        onSelect={onSelect}
        onAdd={vi.fn()}
        onOpenSettings={vi.fn()}
      />,
    );

    await user.click(screen.getByText("uno"));
    expect(onSelect).toHaveBeenCalledWith("p1");
  });

  it("marca con una X los proyectos cuya carpeta ya no existe", () => {
    render(
      <Sidebar
        projects={[
          {
            ...base,
            id: "p1",
            name: "borrado",
            path: "C:/borrado",
            githubOwner: null,
            githubRepo: null,
            pathExists: false,
          },
          { ...base, id: "p2", name: "vivo", path: "C:/vivo", githubOwner: null, githubRepo: null, pathExists: true },
        ]}
        selectedId={null}
        onSelect={vi.fn()}
        onAdd={vi.fn()}
        onOpenSettings={vi.fn()}
      />,
    );

    expect(
      screen.getByRole("img", { name: /la carpeta ya no existe/i }),
    ).toBeInTheDocument();
    expect(screen.getAllByRole("img", { name: /la carpeta ya no existe/i })).toHaveLength(1);
  });

  it("muestra un spinner mientras busca la carpeta en los discos", () => {
    render(
      <Sidebar
        projects={[
          {
            ...base,
            id: "p1",
            name: "perdido",
            path: "C:/perdido",
            githubOwner: null,
            githubRepo: null,
            pathExists: false,
          },
        ]}
        selectedId={null}
        searchingIds={["p1"]}
        onSelect={vi.fn()}
        onAdd={vi.fn()}
        onOpenSettings={vi.fn()}
      />,
    );

    expect(
      screen.getByRole("status", { name: /buscando la carpeta en los discos/i }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("img", { name: /la carpeta ya no existe/i }),
    ).not.toBeInTheDocument();
  });

  it("usa el logo del proyecto y cae en las iniciales si no hay", () => {
    render(
      <Sidebar
        projects={[
          { ...base, id: "p1", name: "con logo", path: "C:/uno", githubOwner: null, githubRepo: null },
          { ...base, id: "p2", name: "sin logo", path: "C:/dos", githubOwner: null, githubRepo: null },
        ]}
        selectedId={null}
        logos={{ p1: "data:image/png;base64,AAAA" }}
        onSelect={vi.fn()}
        onAdd={vi.fn()}
        onOpenSettings={vi.fn()}
      />,
    );

    const projectLogo = screen
      .getByText("con logo")
      .closest("button")
      ?.querySelector("img");
    expect(projectLogo).toHaveAttribute("src", "data:image/png;base64,AAAA");
    expect(
      screen.getByText("sin logo").closest("button")?.querySelector("img"),
    ).toBeNull();
    expect(screen.getByText("sin logo").closest("button")).toHaveTextContent(/sl/i);
  });

  it("muestra el estado vacío", () => {
    render(
      <Sidebar
        projects={[]}
        selectedId={null}
        onSelect={vi.fn()}
        onAdd={vi.fn()}
        onOpenSettings={vi.fn()}
      />,
    );
    expect(screen.getByText(/sin proyectos/i)).toBeInTheDocument();
  });

  it("filtra por repositorio y permite volver a la lista completa", async () => {
    const user = userEvent.setup();
    render(
      <Sidebar
        projects={[
          { ...base, id: "p1", name: "Escritorio", path: "C:/app", githubOwner: "mla", githubRepo: "desktop" },
          { ...base, id: "p2", name: "Punto de venta", path: "C:/pos", githubOwner: "mla", githubRepo: "mlapos" },
        ]}
        selectedId="p1"
        onSelect={vi.fn()}
        onAdd={vi.fn()}
        onOpenSettings={vi.fn()}
      />,
    );

    const search = screen.getByRole("searchbox", { name: /buscar proyecto/i });
    await user.type(search, "MLAPOS");
    expect(screen.getByText("Punto de venta")).toBeVisible();
    expect(screen.queryByText("Escritorio")).not.toBeInTheDocument();

    await user.type(search, "-otro");
    expect(screen.getByRole("status")).toHaveTextContent(/no hay proyectos/i);
    await user.clear(search);
    expect(screen.getByText("Escritorio").closest("button")).toHaveAttribute("aria-current", "true");
  });

  it("muestra indicador de tarea en curso y check al terminar en cada proyecto", () => {
    useProjectTasksStore.getState().patch("p1", (prev) => ({
      ...prev,
      badge: { status: "running", label: "Compilando v1.0.2…" },
    }));
    useProjectTasksStore.getState().patch("p2", (prev) => ({
      ...prev,
      badge: { status: "done", label: "Compilación lista v2.0.0" },
    }));

    render(
      <Sidebar
        projects={[
          { ...base, id: "p1", name: "uno", path: "C:/uno", githubOwner: "mla", githubRepo: "uno" },
          { ...base, id: "p2", name: "dos", path: "C:/dos", githubOwner: "mla", githubRepo: "dos" },
        ]}
        selectedId="p1"
        onSelect={vi.fn()}
        onAdd={vi.fn()}
        onOpenSettings={vi.fn()}
      />,
    );

    expect(screen.getByRole("status", { name: /compilando v1\.0\.2/i })).toBeInTheDocument();
    expect(screen.getByRole("status", { name: /listo: compilación lista v2\.0\.0/i })).toBeInTheDocument();
  });

  it("muestra de inmediato un proyecto recién añadido aunque hubiera un filtro activo", async () => {
    const user = userEvent.setup();
    const initial: Project[] = [
      { ...base, id: "p1", name: "alpha", path: "C:/alpha", githubOwner: null, githubRepo: null },
      { ...base, id: "p2", name: "beta", path: "C:/beta", githubOwner: null, githubRepo: null },
    ];
    const { rerender } = render(
      <Sidebar
        projects={initial}
        selectedId="p1"
        onSelect={() => {}}
        onAdd={() => {}}
        onOpenSettings={() => {}}
      />,
    );

    await user.type(screen.getByRole("searchbox", { name: /buscar proyecto/i }), "beta");
    expect(screen.queryByRole("button", { name: /alpha/i })).not.toBeInTheDocument();

    const added: Project = {
      ...base,
      id: "p3",
      name: "nuevo-app",
      path: "C:/nuevo-app",
      githubOwner: null,
      githubRepo: null,
    };
    rerender(
      <Sidebar
        projects={upsertProject(initial, added)}
        selectedId="p3"
        onSelect={() => {}}
        onAdd={() => {}}
        onOpenSettings={() => {}}
      />,
    );

    expect(screen.getByRole("button", { name: /nuevo-app/i })).toBeInTheDocument();
    expect(upsertProject([added], { ...added, name: "renombrado" })).toEqual([
      { ...added, name: "renombrado" },
    ]);
  });
});

describe("EmptyState", () => {
  it("invita a añadir un proyecto", async () => {
    const user = userEvent.setup();
    const onAdd = vi.fn();
    render(<EmptyState onAdd={onAdd} />);

    await user.click(screen.getByRole("button", { name: /añadir proyecto/i }));
    expect(onAdd).toHaveBeenCalledTimes(1);
  });
});
