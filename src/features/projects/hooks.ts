import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api } from "@/lib/api";

export const queryKeys = {
  projects: ["projects"] as const,
  github: ["github"] as const,
  detections: (projectId: string) =>
    ["projects", projectId, "detections"] as const,
};

export function useProjects() {
  return useQuery({ queryKey: queryKeys.projects, queryFn: api.listProjects });
}

export function useGithubConnection() {
  return useQuery({
    queryKey: queryKeys.github,
    queryFn: api.githubConnection,
  });
}

export function useDetections(projectId: string | null) {
  return useQuery({
    queryKey: queryKeys.detections(projectId ?? "none"),
    queryFn: () => api.detections(projectId as string),
    enabled: Boolean(projectId),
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
