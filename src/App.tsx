import type { SettingsTab } from "@/features/settings/SettingsPage";
import { usePreviewStore } from "@/features/publish/preview-store";
import { Suspense, lazy, useEffect, useRef, useState } from "react";
import {
  QueryCache,
  QueryClient,
  QueryClientProvider,
  useQueryClient,
} from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";
import { PlusIcon, SettingsIcon } from "lucide-react";

import { AppLayout } from "@/app/layout";
import { ContextAction } from "@/components/ui/context-menu";
import { ErrorState, LoadingState } from "@/components/state";
import { Toaster } from "@/components/ui/sonner";
import { EmptyState } from "@/features/projects/EmptyState";
import { ProjectWorkspace } from "@/features/git/ProjectWorkspace";
import {
  applyAddedProject,
  applyRemovedProject,
  queryKeys,
  useGithubConnection,
  useProjectLogos,
  useProjects,
} from "@/features/projects/hooks";
import { Sidebar } from "@/features/projects/Sidebar";
import { ProjectContextActions } from "@/features/projects/ProjectContextActions";
import { useAppUpdaterStore } from "@/features/updater/updater-store";
import { api, toAppError } from "@/lib/api";
import type { Project } from "@/lib/bindings";
import { notifyErrorOnce } from "@/lib/notify";
import { strings } from "@/lib/strings";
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
  const { data: logos = {} } = useProjectLogos(projects.map((project) => project.id));
  const { data: connection, refetch: refetchGithub } = useGithubConnection();

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [settings, setSettings] = useState<SettingsTab | null>(null);
  function openSettings(section: "general" | "updates" = "general") {
    usePreviewStore.getState().close();
    setSettings(section);
  }

  // Proyectos cuya carpeta desapareció: se busca una carpeta con el mismo
  // nombre en todos los discos y, si aparece, se actualiza la ruta sola.
  const relocateAttempts = useRef(new Map<string, number>());
  const relocating = useRef(new Set<string>());
  const [searchingIds, setSearchingIds] = useState<string[]>([]);

  useEffect(() => {
    const now = Date.now();
    const pending = projects
      .filter((project) => project.pathExists === false)
      .map((project) => project.id)
      .filter(
        (id) =>
          !relocating.current.has(id) &&
          now - (relocateAttempts.current.get(id) ?? 0) >= 60_000,
      );
    if (pending.length === 0) return;

    for (const id of pending) {
      relocateAttempts.current.set(id, now);
      relocating.current.add(id);
    }
    setSearchingIds(Array.from(relocating.current));

    void api
      .relocateMissingProjects(pending)
      .then((moved) => {
        for (const project of moved) {
          toast.success(
            strings.overview.folderRelocated
              .replace("{name}", project.name)
              .replace("{path}", project.path),
          );
        }
        if (moved.length > 0) {
          void queryClient.invalidateQueries();
        }
      })
      .catch(() => undefined)
      .finally(() => {
        for (const id of pending) relocating.current.delete(id);
        setSearchingIds(Array.from(relocating.current));
      });
  }, [projects, queryClient]);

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
    if (!("__TAURI_INTERNALS__" in window)) return;
    const timer = window.setTimeout(() => {
      const updater = useAppUpdaterStore.getState();
      void updater.loadCurrentVersion();
      void updater.checkForUpdates({ silent: true });
    }, 1500);
    return () => window.clearTimeout(timer);
  }, []);

  useEffect(() => {
    const unlisteners: Array<() => void> = [];
    let disposed = false;

    const register = (promise: Promise<() => void>) => {
      void promise
        .then((unlisten) => {
          if (disposed) unlisten();
          else unlisteners.push(unlisten);
        })
        .catch(() => undefined);
    };

    register(
      listen<Project>("project://added", ({ payload }) => {
        if (payload && typeof payload.id === "string") {
          void applyAddedProject(queryClient, payload);
        } else {
          void queryClient.invalidateQueries({ queryKey: queryKeys.projects });
        }
      }),
    );

    register(
      listen<string>("project://removed", ({ payload }) => {
        if (typeof payload === "string") {
          void applyRemovedProject(queryClient, payload);
        } else {
          void queryClient.invalidateQueries({ queryKey: queryKeys.projects });
        }
      }),
    );

    return () => {
      disposed = true;
      for (const unlisten of unlisteners) unlisten();
    };
  }, [queryClient]);

  function handleSelect(id: string) {
    setSettings(null);
    setSelectedId(id);
    void api.touchProject(id).catch(() => undefined);
  }

  async function changeProjectIcon(project: Project, reset = false) {
    try {
      let path: string | null = null;
      if (!reset) {
        path = await openDialog({
          title: "Cambiar icono del proyecto",
          multiple: false,
          filters: [{ name: "Imágenes", extensions: ["png", "jpg", "jpeg", "webp", "gif", "svg", "ico"] }],
        });
        if (path === null) return;
      }
      const updated = await api.setProjectIcon(project.id, path);
      queryClient.setQueryData<Project[]>(queryKeys.projects, (current) =>
        current?.map((item) => item.id === updated.id ? updated : item)
      );
      await queryClient.invalidateQueries({ queryKey: queryKeys.projectLogos });
      toast.success(reset ? "Icono automático restaurado" : "Icono actualizado");
    } catch (error) {
      toast.error(toAppError(error).message);
    }
  }

  return (
    <>
      <AppLayout
        onSelectProject={handleSelect}
        contextActions={
          <>
            {!settings && selected && <ProjectContextActions project={selected} onChangeIcon={changeProjectIcon} />}
            <ContextAction onClick={() => setAddOpen(true)}>
              <PlusIcon aria-hidden="true" />
              {strings.sidebar.add}
            </ContextAction>
            <ContextAction onClick={() => openSettings()}>
              <SettingsIcon aria-hidden="true" />
              {strings.sidebar.settings}
            </ContextAction>
          </>
        }
        sidebar={
          <Sidebar
            projects={projects}
            selectedId={settings ? null : selected?.id ?? null}
            loading={isLoading}
            logos={logos}
            searchingIds={searchingIds}
            onSelect={handleSelect}
            onAdd={() => setAddOpen(true)}
            onOpenSettings={() => openSettings()}
            onOpenUpdates={() => openSettings("updates")}
            settingsActive={!!settings}
            onChangeIcon={changeProjectIcon}
          />
        }
      >
        {settings && (
          <Suspense fallback={<LoadingState />}>
            <SettingsPage
              tab={settings}
              onTabChange={setSettings}
              onBack={() => setSettings(null)}
              connection={connection ?? null}
              onChanged={() => void refetchGithub()}
            />
          </Suspense>
        )}
        <div hidden={!!settings} className="h-full">
        {selected ? (
          <ProjectWorkspace
            key={selected.id}
            project={selected}
            searchingFolder={searchingIds.includes(selected.id)}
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
        </div>
      </AppLayout>

      {addOpen ? (
        <Suspense fallback={null}>
          <AddProjectDialog
            open
            githubConnected={
              connection === undefined ? undefined : Boolean(connection)
            }
            onOpenChange={setAddOpen}
            onAdded={(project) => {
              setSettings(null);
              setSelectedId(project.id);
              // Cancela cualquier refetch viejo (p. ej. al volver del diálogo nativo)
              // y pinta el proyecto de inmediato en la barra lateral.
              void applyAddedProject(queryClient, project);
            }}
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
