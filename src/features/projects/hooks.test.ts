import { QueryClient } from "@tanstack/react-query";
import { describe, expect, it, vi } from "vitest";

import type { Project } from "@/lib/bindings";
import { applyAddedProject, queryKeys } from "./hooks";

function makeProject(id: string, name: string): Project {
  return {
    id,
    name,
    path: `D:/Projects/${name}`,
    remoteUrl: null,
    defaultBranch: "main",
    githubOwner: null,
    githubRepo: null,
    createdAt: "2026-12-19T00:00:00Z",
    lastOpenedAt: null,
    isGitRepo: true,
    pathExists: true,
    hasCustomIcon: false,
  };
}

describe("applyAddedProject", () => {
  it("cancela un refetch obsoleto en vuelo y mantiene el proyecto recién agregado", async () => {
    const existing = makeProject("p1", "Existente");
    const added = makeProject("p2", "Nuevo");

    let resolveStale!: (value: Project[]) => void;
    const stalePromise = new Promise<Project[]>((resolve) => {
      resolveStale = resolve;
    });

    const queryFn = vi
      .fn<() => Promise<Project[]>>()
      .mockReturnValueOnce(stalePromise)
      .mockResolvedValueOnce([existing, added]);

    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    client.setQueryData(queryKeys.projects, [existing]);

    // Simula un refetch previo (p. ej. refetchOnWindowFocus al cerrar el selector de carpetas).
    const inflight = client.fetchQuery({
      queryKey: queryKeys.projects,
      queryFn,
    });

    // Ahora se añade el nuevo proyecto antes de que termine el refetch viejo.
    const applyPromise = applyAddedProject(client, added);

    // Resuelve el refetch obsoleto con la lista vieja.
    resolveStale([existing]);
    await Promise.allSettled([inflight, applyPromise]);

    const cached = client.getQueryData<Project[]>(queryKeys.projects);
    expect(cached?.map((p) => p.id)).toEqual(["p1", "p2"]);
  });
});
