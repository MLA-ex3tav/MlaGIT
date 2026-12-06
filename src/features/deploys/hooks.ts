import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { api, toAppError } from "@/lib/api";

export const providerKeys = {
  all: ["providers"] as const,
  deploys: (projectId: string) =>
    ["providers", "deploys", projectId] as const,
};

export function useProviders() {
  return useQuery({
    queryKey: providerKeys.all,
    queryFn: api.providersList,
    staleTime: 30_000,
  });
}

export function useDeploys(projectId: string) {
  return useQuery({
    queryKey: providerKeys.deploys(projectId),
    queryFn: () => api.providersDeploys(projectId),
    refetchInterval: 180_000,
  });
}

export function useProviderAction<TArgs, TResult>(
  action: (args: TArgs) => Promise<TResult>,
  onSuccess?: (data: TResult) => void,
) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: action,
    onSuccess: (data) => {
      void queryClient.invalidateQueries({ queryKey: providerKeys.all });
      onSuccess?.(data);
    },
    onError: (error) => {
      toast.error(toAppError(error).message);
    },
  });
}
