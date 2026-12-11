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
