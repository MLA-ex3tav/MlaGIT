import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";

import { usePreviewStore } from "@/features/publish/preview-store";
import { useProjectTasksStore } from "@/features/publish/project-tasks-store";
import { ProjectWorkspace } from "./ProjectWorkspace";

vi.mock("@/features/publish/hooks", () => ({ usePublishInfo: () => ({}) }));
vi.mock("@/features/projects/hooks", () => ({ useRemoveProject: () => ({}) }));
vi.mock("@/features/projects/ProjectOverview", () => ({ ProjectOverview: () => <p>Publicar versión</p> }));
vi.mock("./CodeTab", () => ({ CodeTab: () => <p>Cambios locales</p> }));
vi.mock("@/features/github/GithubTab", () => ({ GithubTab: () => <p>Releases de GitHub</p> }));
vi.mock("@/features/deploys/DeploysTab", () => ({ DeploysTab: () => <p>Proveedores de despliegue</p> }));

it("permite navegar con el teclado y conserva la sección activa al abrir el visor", async () => {
  const user = userEvent.setup();
  render(
    <QueryClientProvider client={new QueryClient()}>
      <ProjectWorkspace
        project={{
          id: "demo",
          name: "Demo",
          path: "C:/demo",
          defaultBranch: "main",
          githubOwner: null,
          githubRepo: null,
          remoteUrl: null,
          createdAt: "2026-12-06T00:00:00Z",
          lastOpenedAt: null,
        }}
        onRemoved={vi.fn()}
      />
    </QueryClientProvider>,
  );

  const publication = screen.getByRole("tab", { name: "Publicación" });
  expect(publication).toHaveAttribute("aria-selected", "true");
  expect(screen.getByRole("tabpanel")).toHaveTextContent("Publicar versión");

  publication.focus();
  await user.keyboard("{ArrowRight}{Enter}");

  const code = screen.getByRole("tab", { name: "Código" });
  expect(code).toHaveFocus();
  expect(code).toHaveAttribute("aria-selected", "true");
  expect(await screen.findByText("Cambios locales")).toBeInTheDocument();
  expect(await screen.findByRole("tabpanel", { name: "Código" })).toHaveTextContent("Cambios locales");
  // La pestaña de publicación sigue montada (oculta) para conservar su estado.
  expect(screen.getByText("Publicar versión")).toBeInTheDocument();

  await act(async () => usePreviewStore.getState().open("demo", "http://localhost:3000"));
  const pane = await screen.findByRole("region", { name: "Ver web" });
  expect(code.closest("[inert]")).toBeInTheDocument();

  await user.click(screen.getByRole("button", { name: "Móvil" }));
  expect(code.closest("[inert]")).toBeNull();
  expect(code).toHaveAttribute("aria-selected", "true");
  expect(pane.previousElementSibling).toContainElement(code);

  await user.click(screen.getByRole("button", { name: "Cerrar" }));
  expect(pane).not.toBeInTheDocument();
  expect(code).toHaveAttribute("aria-selected", "true");
});

it("abre y cierra la consola desde la cabecera del proyecto", async () => {
  const user = userEvent.setup();
  useProjectTasksStore.getState().reset();
  render(
    <QueryClientProvider client={new QueryClient()}>
      <ProjectWorkspace
        project={{
          id: "demo",
          name: "Demo",
          path: "C:/demo",
          defaultBranch: "main",
          githubOwner: null,
          githubRepo: null,
          remoteUrl: null,
          createdAt: "2026-12-06T00:00:00Z",
          lastOpenedAt: null,
        }}
        onRemoved={vi.fn()}
      />
    </QueryClientProvider>,
  );

  await user.click(screen.getByRole("button", { name: "Abrir consola" }));
  expect(useProjectTasksStore.getState().console).toEqual({
    open: true,
    projectId: "demo",
    projectName: "Demo",
    tab: "terminal",
  });

  await user.click(screen.getByRole("button", { name: "Cerrar consola" }));
  expect(useProjectTasksStore.getState().console.open).toBe(false);
});
