import {
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { api } from "@/lib/api";
import type { Project } from "@/lib/bindings";

export const queryKeys = {
  projects: ["projects"] as const,
  projectLogos: ["project-logos"] as const,
  github: ["github"] as const,
  detections: (projectId: string) =>
    ["projects", projectId, "detections"] as const,
};

/** Inserta o actualiza un proyecto en la lista cacheada sin esperar al refetch. */
export function upsertProject(
  projects: Project[] | undefined,
  project: Project,
): Project[] {
  const list = projects ?? [];
  return list.some((item) => item.id === project.id)
    ? list.map((item) => (item.id === project.id ? project : item))
    : [...list, project];
}

/**
 * Cancela cualquier refetch en curso (p. ej. el disparado por `refetchOnWindowFocus`
 * al cerrarse el selector nativo de carpetas) antes de insertar el proyecto en caché,
 * evitando que una respuesta vieja sobrescriba la lista y oculte el proyecto nuevo.
 */
export async function applyAddedProject(
  queryClient: QueryClient,
  project: Project,
): Promise<void> {
  await queryClient.cancelQueries({ queryKey: queryKeys.projects });
  queryClient.setQueryData<Project[]>(queryKeys.projects, (current) =>
    upsertProject(current, project),
  );
  await queryClient.refetchQueries({
    queryKey: queryKeys.projects,
    type: "active",
  });
}

export async function applyRemovedProject(
  queryClient: QueryClient,
  projectId: string,
): Promise<void> {
  await queryClient.cancelQueries({ queryKey: queryKeys.projects });
  queryClient.setQueryData<Project[]>(queryKeys.projects, (current) =>
    (current ?? []).filter((item) => item.id !== projectId),
  );
  await queryClient.refetchQueries({
    queryKey: queryKeys.projects,
    type: "active",
  });
}

export function useProjects() {
  return useQuery({
    queryKey: queryKeys.projects,
    queryFn: api.listProjects,
    staleTime: 30_000,
    // Al volver a la ventana se revisa si alguna carpeta desapareció.
    refetchOnWindowFocus: true,
  });
}

export function useProjectLogos(projectIds: string[]) {
  const ids = [...projectIds].sort().join(",");
  return useQuery({
    queryKey: [...queryKeys.projectLogos, ids],
    queryFn: async () => {
      const logos = await api.projectLogos();
      return Object.fromEntries(
        logos.map((logo) => [logo.projectId, logo.dataUrl]),
      ) as Record<string, string>;
    },
    enabled: projectIds.length > 0,
    staleTime: 60_000,
    refetchOnWindowFocus: true,
  });
}

export function useGithubConnection() {
  return useQuery({
    queryKey: queryKeys.github,
    queryFn: api.githubConnection,
    staleTime: 60_000,
  });
}

export function useDetections(projectId: string | null) {
  return useQuery({
    queryKey: queryKeys.detections(projectId ?? "none"),
    queryFn: () => api.detections(projectId as string),
    enabled: Boolean(projectId),
    staleTime: 5 * 60_000,
  });
}

export function useRemoveProject() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.removeProject,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects });
    },
  });
}
