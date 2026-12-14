import { Suspense, lazy, useEffect, useState } from "react";
import {
  QueryCache,
  QueryClient,
  QueryClientProvider,
  useQueryClient,
} from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";

import { AppLayout } from "@/app/layout";
import { ErrorState, LoadingState } from "@/components/state";
import { Toaster } from "@/components/ui/sonner";
import { TopProgressBar } from "@/components/top-progress-bar";
import { EmptyState } from "@/features/projects/EmptyState";
import { ProjectWorkspace } from "@/features/git/ProjectWorkspace";
import {
  queryKeys,
  useGithubConnection,
  useProjects,
} from "@/features/projects/hooks";
import { Sidebar } from "@/features/projects/Sidebar";
import { api, toAppError } from "@/lib/api";
import { notifyErrorOnce } from "@/lib/notify";
import { useTheme } from "@/lib/theme";

// Los diálogos y los ajustes solo se descargan cuando se abren.
const AddProjectDialog = lazy(() =>
  import("@/features/projects/AddProjectDialog").then((module) => ({
    default: module.AddProjectDialog,
  })),
);
const SettingsPage = lazy(() =>
  import("@/features/settings/SettingsPage").then((module) => ({
    default: module.SettingsPage,
  })),
);

const queryClient = new QueryClient({
  queryCache: new QueryCache({
    onError: (error) => {
      const parsed = toAppError(error);
      notifyErrorOnce(parsed.message, `${parsed.code}:${parsed.message}`);
    },
  }),
  defaultOptions: {
    queries: { retry: 1, refetchOnWindowFocus: false },
  },
});

function Shell() {
  const queryClient = useQueryClient();
  const { resolvedTheme } = useTheme();
  const { data: projects = [], isLoading, isError, error, refetch } = useProjects();
  const { data: connection, refetch: refetchGithub } = useGithubConnection();

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);

  const selected = projects.find((project) => project.id === selectedId) ?? projects[0];

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    let cancelled = false;
    // Se carga el API de ventana y se aplica el tema después del primer pintado
    // para no competir con el arranque de React.
    const apply = () => {
      if (cancelled) return;
      void import("@tauri-apps/api/window")
        .then(({ getCurrentWindow }) =>
          getCurrentWindow().setTheme(resolvedTheme === "light" ? "light" : "dark"),
        )
        .catch(() => undefined);
    };
    const idle =
      typeof window.requestIdleCallback === "function"
        ? window.requestIdleCallback(apply, { timeout: 800 })
        : window.setTimeout(apply, 0);
    return () => {
      cancelled = true;
      if (typeof window.cancelIdleCallback === "function") {
        window.cancelIdleCallback(idle);
      } else {
        window.clearTimeout(idle);
      }
    };
  }, [resolvedTheme]);

  useEffect(() => {
    if (projects.length === 0) {
      if (selectedId !== null) setSelectedId(null);
      return;
    }
    if (!selectedId || !projects.some((project) => project.id === selectedId)) {
      setSelectedId(projects[0].id);
    }
  }, [projects, selectedId]);

  useEffect(() => {
    const unlisteners: Array<() => void> = [];
    let disposed = false;
    const invalidate = () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects });
    };

    for (const event of [
      "project://added",
      "project://removed",
      "project://touched",
    ]) {
      void listen(event, invalidate)
        .then((unlisten) => {
          if (disposed) unlisten();
          else unlisteners.push(unlisten);
        })
        .catch(() => undefined);
    }

    return () => {
      disposed = true;
      for (const unlisten of unlisteners) unlisten();
    };
  }, [queryClient]);

  function handleSelect(id: string) {
    setSelectedId(id);
    void api.touchProject(id).catch(() => undefined);
  }

  return (
    <>
      <TopProgressBar />
      <AppLayout
        sidebar={
          <Sidebar
            projects={projects}
            selectedId={selected?.id ?? null}
            loading={isLoading}
            onSelect={handleSelect}
            onAdd={() => setAddOpen(true)}
            onOpenSettings={() => setSettingsOpen(true)}
          />
        }
      >
        {selected ? (
          <ProjectWorkspace
            key={selected.id}
            project={selected}
            onRemoved={() => setSelectedId(null)}
          />
        ) : isLoading ? (
          <div className="grid h-full place-items-center">
            <LoadingState />
          </div>
        ) : isError ? (
          <div className="grid h-full place-items-center">
            <ErrorState error={error} onRetry={() => void refetch()} />
          </div>
        ) : (
          <EmptyState onAdd={() => setAddOpen(true)} />
        )}
      </AppLayout>

      {addOpen ? (
        <Suspense fallback={null}>
          <AddProjectDialog
            open
            onOpenChange={setAddOpen}
            onAdded={(project) => {
              setSelectedId(project.id);
              void queryClient.invalidateQueries({ queryKey: queryKeys.projects });
            }}
          />
        </Suspense>
      ) : null}

      {settingsOpen ? (
        <Suspense fallback={null}>
          <SettingsPage
            open
            onOpenChange={setSettingsOpen}
            connection={connection ?? null}
            onChanged={() => void refetchGithub()}
          />
        </Suspense>
      ) : null}

      <Toaster position="bottom-right" />
    </>
  );
}

export default function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <Shell />
    </QueryClientProvider>
  );
}
