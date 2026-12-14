import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { api, toAppError } from "@/lib/api";

export const githubKeys = {
  all: ["github"] as const,
  pulls: (projectId: string, status: string) =>
    ["github", projectId, "pulls", status] as const,
  detail: (projectId: string, number: number) =>
    ["github", projectId, "pull", number] as const,
  actions: (projectId: string) =>
    ["github", projectId, "actions"] as const,
  releases: (projectId: string) =>
    ["github", projectId, "releases"] as const,
  rate: ["github", "rate"] as const,
};

export function usePulls(projectId: string, status: "open" | "closed") {
  return useQuery({
    queryKey: githubKeys.pulls(projectId, status),
    queryFn: () => api.githubPulls(projectId, status),
    staleTime: 60_000,
  });
}

export function usePullDetail(projectId: string, number: number | null) {
  return useQuery({
    queryKey: githubKeys.detail(projectId, number ?? 0),
    queryFn: () => api.githubPullDetail(projectId, number as number),
    enabled: number !== null,
    staleTime: 30_000,
  });
}

export function useActions(projectId: string) {
  return useQuery({
    queryKey: githubKeys.actions(projectId),
    queryFn: () => api.githubActions(projectId),
    staleTime: 60_000,
  });
}

export function useReleases(projectId: string) {
  return useQuery({
    queryKey: githubKeys.releases(projectId),
    queryFn: () => api.githubReleases(projectId),
    staleTime: 60_000,
  });
}

export function useRateLimit() {
  return useQuery({
    queryKey: githubKeys.rate,
    queryFn: api.githubRateLimit,
    refetchInterval: 15_000,
    staleTime: 0,
    meta: { silent: true },
  });
}

export function useGithubAction<TArgs, TResult>(
  action: (args: TArgs) => Promise<TResult>,
  onSuccess?: (data: TResult) => void,
) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: action,
    onSuccess: (data) => {
      void queryClient.invalidateQueries({ queryKey: githubKeys.all });
      onSuccess?.(data);
    },
    onError: (error) => {
      toast.error(toAppError(error).message);
    },
  });
}
