import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { api, toAppError } from "@/lib/api";

export const gitKeys = {
  all: (projectId: string) => ["git", projectId] as const,
  status: (projectId: string) => ["git", projectId, "status"] as const,
  diff: (projectId: string, staged: boolean, path: string | null) =>
    ["git", projectId, "diff", staged, path ?? ""] as const,
  commitDiff: (projectId: string, sha: string) =>
    ["git", projectId, "commit", sha] as const,
  log: (projectId: string) => ["git", projectId, "log"] as const,
  branches: (projectId: string) => ["git", projectId, "branches"] as const,
  conflicts: (projectId: string) => ["git", projectId, "conflicts"] as const,
};

export function useStatus(projectId: string) {
  return useQuery({
    queryKey: gitKeys.status(projectId),
    queryFn: () => api.gitStatus(projectId),
    refetchInterval: 3000,
    refetchIntervalInBackground: false,
    meta: { silent: true },
  });
}

export function useDiff(
  projectId: string,
  staged: boolean,
  path: string | null,
  enabled = true,
) {
  return useQuery({
    queryKey: gitKeys.diff(projectId, staged, path),
    queryFn: () => api.gitDiff(projectId, staged, path),
    enabled: enabled && Boolean(path),
  });
}

export function useCommitDiff(projectId: string, sha: string | null) {
  return useQuery({
    queryKey: gitKeys.commitDiff(projectId, sha ?? ""),
    queryFn: () => api.gitCommitDiff(projectId, sha as string, null),
    enabled: Boolean(sha),
  });
}

export function useLog(projectId: string) {
  return useQuery({
    queryKey: gitKeys.log(projectId),
    queryFn: () => api.gitLog(projectId),
  });
}

export function useBranches(projectId: string) {
  return useQuery({
    queryKey: gitKeys.branches(projectId),
    queryFn: () => api.gitBranches(projectId),
  });
}

export function useConflicts(projectId: string) {
  return useQuery({
    queryKey: gitKeys.conflicts(projectId),
    queryFn: () => api.gitConflicts(projectId),
  });
}

export function useGitAction<TArgs, TResult>(
  projectId: string,
  action: (args: TArgs) => Promise<TResult>,
  onSuccess?: (data: TResult) => void,
) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: action,
    onSuccess: (data) => {
      void queryClient.invalidateQueries({ queryKey: gitKeys.all(projectId) });
      onSuccess?.(data);
    },
    onError: (error) => {
      toast.error(toAppError(error).message);
    },
  });
}
