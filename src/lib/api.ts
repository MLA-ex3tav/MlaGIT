import { commands } from "@/lib/bindings";
import type {
  Detection,
  GithubConnection,
  Project,
  ProjectAdded,
} from "@/lib/bindings";

export type AppErrorShape = {
  code: string;
  message: string;
  retryable: boolean;
  details?: string | null;
};

export function toAppError(error: unknown): AppErrorShape {
  if (typeof error === "object" && error !== null) {
    const candidate = error as Partial<AppErrorShape>;
    if (
      typeof candidate.code === "string" &&
      typeof candidate.message === "string"
    ) {
      return {
        code: candidate.code,
        message: candidate.message,
        retryable: Boolean(candidate.retryable),
        details: candidate.details ?? null,
      };
    }
  }
  if (error instanceof Error) {
    return { code: "INTERNAL", message: error.message, retryable: false };
  }
  return {
    code: "INTERNAL",
    message: "Ocurrió un error inesperado.",
    retryable: false,
  };
}

export const api = {
  listProjects: (): Promise<Project[]> => commands.projectsList(),
  addLocal: (path: string, init: boolean): Promise<ProjectAdded> =>
    commands.projectsAddLocal(path, init),
  clone: (repoFullName: string, dest: string): Promise<ProjectAdded> =>
    commands.projectsClone(repoFullName, dest),
  detections: (projectId: string): Promise<Detection[]> =>
    commands.projectsDetections(projectId),
  removeProject: (projectId: string): Promise<null> =>
    commands.projectsRemove(projectId),
  touchProject: (projectId: string): Promise<null> =>
    commands.projectsTouch(projectId),
  githubConnection: (): Promise<GithubConnection | null> =>
    commands.githubConnection(),
  connectGithub: (token: string): Promise<GithubConnection> =>
    commands.githubConnect(token),
  disconnectGithub: (): Promise<null> => commands.githubDisconnect(),
};
