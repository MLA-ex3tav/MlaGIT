import { useEffect, useState } from "react";
import { QueryClient, QueryClientProvider, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";

import { AppLayout } from "@/app/layout";
import { Toaster } from "@/components/ui/sonner";
import { AddProjectDialog } from "@/features/projects/AddProjectDialog";
import { EmptyState } from "@/features/projects/EmptyState";
import { ProjectWorkspace } from "@/features/git/ProjectWorkspace";
import {
  queryKeys,
  useGithubConnection,
  useProjects,
} from "@/features/projects/hooks";
import { Sidebar } from "@/features/projects/Sidebar";
import { SettingsPage } from "@/features/settings/SettingsPage";
import { api } from "@/lib/api";

const queryClient = new QueryClient({
  defaultOptions: {
    queries: { retry: 1, refetchOnWindowFocus: false },
  },
});

function Shell() {
  const queryClient = useQueryClient();
  const { data: projects = [], isLoading } = useProjects();
  const { data: connection, refetch: refetchGithub } = useGithubConnection();

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);

  const selected = projects.find((project) => project.id === selectedId) ?? null;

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
      <AppLayout
        sidebar={
          <Sidebar
            projects={projects}
            selectedId={selectedId}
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
        ) : (
          <EmptyState onAdd={() => setAddOpen(true)} />
        )}
      </AppLayout>

      <AddProjectDialog
        open={addOpen}
        onOpenChange={setAddOpen}
        onAdded={(project) => {
          setSelectedId(project.id);
          void queryClient.invalidateQueries({ queryKey: queryKeys.projects });
        }}
      />

      <SettingsPage
        open={settingsOpen}
        onOpenChange={setSettingsOpen}
        connection={connection ?? null}
        onChanged={() => void refetchGithub()}
      />

      <Toaster theme="dark" position="bottom-right" />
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
