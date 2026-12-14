import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";

import { api } from "@/lib/api";
import type { LastVersion } from "@/lib/bindings";

const LAST_VERSION_TTL = 2 * 60_000;

type CachedLastVersion = { data: LastVersion; at: number };

function lastVersionCacheKey(projectId: string) {
  return `mlagit:last-version:${projectId}`;
}

function readLastVersionCache(projectId: string): CachedLastVersion | null {
  try {
    const raw = window.localStorage.getItem(lastVersionCacheKey(projectId));
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<CachedLastVersion>;
    if (
      !parsed ||
      typeof parsed.at !== "number" ||
      typeof parsed.data !== "object" ||
      parsed.data === null
    ) {
      return null;
    }
    return { data: parsed.data as LastVersion, at: parsed.at };
  } catch {
    return null;
  }
}

function writeLastVersionCache(projectId: string, data: LastVersion) {
  try {
    window.localStorage.setItem(
      lastVersionCacheKey(projectId),
      JSON.stringify({ data, at: Date.now() } satisfies CachedLastVersion),
    );
  } catch {
    // Sin almacenamiento: se comporta como antes, solo sin caché local.
  }
}

export function usePublishInfo(projectId: string) {
  return useQuery({
    queryKey: ["publish", projectId],
    queryFn: () => api.publishInfo(projectId),
    staleTime: 30_000,
    meta: { silent: true },
  });
}

export function useLastVersion(projectId: string) {
  // La última versión se enseña al instante desde localStorage y se refresca
  // en segundo plano si la copia local ya venció.
  const cached = useMemo(() => readLastVersionCache(projectId), [projectId]);
  return useQuery({
    queryKey: ["publish", projectId, "last-version"],
    queryFn: async () => {
      const data = await api.publishLastVersion(projectId);
      writeLastVersionCache(projectId, data);
      return data;
    },
    initialData: cached?.data,
    initialDataUpdatedAt: cached?.at,
    staleTime: LAST_VERSION_TTL,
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
