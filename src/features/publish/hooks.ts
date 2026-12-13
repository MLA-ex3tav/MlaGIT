import { useQuery } from "@tanstack/react-query";

import { api } from "@/lib/api";

export function usePublishInfo(projectId: string) {
  return useQuery({
    queryKey: ["publish", projectId],
    queryFn: () => api.publishInfo(projectId),
    staleTime: 30_000,
    meta: { silent: true },
  });
}

export function useLastVersion(projectId: string) {
  return useQuery({
    queryKey: ["publish", projectId, "last-version"],
    queryFn: () => api.publishLastVersion(projectId),
    staleTime: 60_000,
    meta: { silent: true },
  });
}

export function useDevStatus(projectId: string) {
  return useQuery({
    queryKey: ["publish", projectId, "dev"],
    queryFn: () => api.publishDevStatus(projectId),
    // Keep the Testear/Detener button in sync while the app is running.
    refetchInterval: (query) => (query.state.data?.running ? 4_000 : false),
    staleTime: 0,
    meta: { silent: true },
  });
}
