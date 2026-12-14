import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api } from "@/lib/api";

export const queryKeys = {
  projects: ["projects"] as const,
  github: ["github"] as const,
  detections: (projectId: string) =>
    ["projects", projectId, "detections"] as const,
};

export function useProjects() {
  return useQuery({
    queryKey: queryKeys.projects,
    queryFn: api.listProjects,
    staleTime: 5 * 60_000,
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
