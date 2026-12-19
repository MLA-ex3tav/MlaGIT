import { CopyIcon, FolderOpenIcon, ImageIcon, RotateCcwIcon } from "lucide-react";
import { toast } from "sonner";

import { ContextAction } from "@/components/ui/context-menu";
import { api, toAppError } from "@/lib/api";
import type { Project } from "@/lib/bindings";

export type ChangeProjectIcon = (project: Project, reset?: boolean) => void;

export function ProjectContextActions({
  project,
  onChangeIcon,
}: {
  project: Project;
  onChangeIcon: ChangeProjectIcon;
}) {
  return (
    <>
      <ContextAction
        disabled={project.pathExists === false}
        onClick={() => void api.openProjectPath(project.id, project.path).catch((error) =>
          toast.error(toAppError(error).message)
        )}
      >
        <FolderOpenIcon aria-hidden="true" />
        Abrir carpeta
      </ContextAction>
      <ContextAction onClick={() => void navigator.clipboard.writeText(project.path)
        .then(() => toast.success("Ruta copiada"))
        .catch(() => toast.error("No se pudo copiar la ruta"))}>
        <CopyIcon aria-hidden="true" />
        Copiar ruta
      </ContextAction>
      <ContextAction onClick={() => onChangeIcon(project)}>
        <ImageIcon aria-hidden="true" />
        Cambiar icono…
      </ContextAction>
      {project.hasCustomIcon ? (
        <ContextAction onClick={() => onChangeIcon(project, true)}>
          <RotateCcwIcon aria-hidden="true" />
          Restaurar icono automático
        </ContextAction>
      ) : null}
    </>
  );
}
