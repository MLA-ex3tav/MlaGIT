import { useQuery } from "@tanstack/react-query";

import { api } from "@/lib/api";

export function usePublishInfo(projectId: string) {
  return useQuery({
    queryKey: ["publish", projectId],
    queryFn: () => api.publishInfo(projectId),
    staleTime: 30_000,
  });
}
