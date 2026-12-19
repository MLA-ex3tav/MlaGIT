import { useState, type FormEvent } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { api, toAppError } from "@/lib/api";
import type { Project } from "@/lib/bindings";
import { strings } from "@/lib/strings";

type AddProjectDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onAdded: (project: Project) => void;
  /** `false` cuando no hay cuenta de GitHub conectada; `undefined` mientras carga. */
  githubConnected?: boolean;
};

type Tab = "local" | "clone";

/** Extrae el nombre de carpeta del repositorio desde un enlace de GitHub o `owner/repo`. */
export function githubRepoFolder(input: string): string | null {
  const trimmed = input.trim();
  if (!trimmed) return null;
  let path = trimmed.split(/[?#]/)[0]!.trim();
  const scp = path.match(/^git@github\.com:(.+)$/i);
  if (scp) {
    path = scp[1]!;
  } else {
    const url = path.match(
      /^(?:https?|ssh):\/\/(?:[^@/]+@)?(?:www\.)?github\.com(?::\d+)?\/(.+)$/i,
    );
    if (url) {
      path = url[1]!;
    } else if (/^(?:www\.)?github\.com\//i.test(path)) {
      path = path.replace(/^(?:www\.)?github\.com\//i, "");
    } else if (/^[a-z][a-z0-9+.-]*:\/\//i.test(path)) {
      return null;
    }
  }
  const parts = path
    .replace(/^\/+|\/+$/g, "")
    .split("/")
    .filter(Boolean);
  if (parts.length < 2) return null;
  const owner = parts[0]!;
  const repo = parts[1]!.replace(/\.git$/i, "");
  if (
    !owner ||
    !repo ||
    owner === "." ||
    owner === ".." ||
    repo === "." ||
    repo === ".." ||
    !/^[A-Za-z0-9_.-]+$/.test(owner) ||
    !/^[A-Za-z0-9_.-]+$/.test(repo)
  ) {
    return null;
  }
  return repo;
}

export function joinDestinationPath(parent: string, child: string): string {
  const clean = parent.trim().replace(/[\\/]+$/, "");
  const separator = parent.includes("\\") ? "\\" : "/";
  return `${clean}${separator}${child}`;
}

export function defaultRepoName(name: string): string {
  const cleaned = name
    .trim()
    .replace(/[^A-Za-z0-9._-]+/g, "-")
    .replace(/^[-.]+|[-.]+$/g, "")
    .slice(0, 100);
  return cleaned || "proyecto";
}

export function AddProjectDialog({
  open,
  onOpenChange,
  onAdded,
  githubConnected,
}: AddProjectDialogProps) {
  const [tab, setTab] = useState<Tab>("local");
  const [path, setPath] = useState("");
  const [init, setInit] = useState(false);
  const [repoFullName, setRepoFullName] = useState("");
  const [dest, setDest] = useState("");
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [githubPrompt, setGithubPrompt] = useState<Project | null>(null);
  const [repoName, setRepoName] = useState("");
  const [repoPrivate, setRepoPrivate] = useState(true);
  const [creatingRepo, setCreatingRepo] = useState(false);

  function handleOpenChange(nextOpen: boolean) {
    if (!nextOpen) {
      setGithubPrompt(null);
      setRepoName("");
      setRepoPrivate(true);
      setError(null);
    }
    onOpenChange(nextOpen);
  }

  async function createRepository() {
    if (!githubPrompt) return;
    setError(null);
    setCreatingRepo(true);
    try {
      const updated = await api.githubCreateRepoForProject(
        githubPrompt.id,
        repoName.trim(),
        repoPrivate,
      );
      onAdded(updated);
      toast.success(strings.toast.githubRepoCreated);
      setGithubPrompt(null);
      setRepoName("");
      setRepoPrivate(true);
      onOpenChange(false);
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setCreatingRepo(false);
    }
  }

  async function browseLocal() {
    try {
      const selected = await openDialog({
        directory: true,
        multiple: false,
        title: strings.add.chooseFolder,
      });
      if (typeof selected === "string") setPath(selected);
    } catch (cause) {
      setError(toAppError(cause).message);
    }
  }

  async function chooseDownloadFolder(): Promise<string | null> {
    try {
      const selected = await openDialog({
        directory: true,
        multiple: false,
        title: strings.add.chooseDownloadFolder,
      });
      if (typeof selected === "string") {
        setDest(selected);
        setError(null);
        return selected;
      }
    } catch (cause) {
      setError(toAppError(cause).message);
    }
    return null;
  }

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError(null);

    if (tab === "local") {
      if (!path.trim()) {
        setError(strings.errors.pathRequired);
        return;
      }
      setPending(true);
      try {
        const added = await api.addLocal(path.trim(), init);
        onAdded(added.project);
        toast.success(strings.toast.projectAdded);
        setPath("");
        setInit(false);
        const linked = Boolean(
          added.project.githubOwner && added.project.githubRepo,
        );
        if (!linked) {
          setRepoName(defaultRepoName(added.project.name));
          setRepoPrivate(true);
          setError(null);
          setGithubPrompt(added.project);
        } else {
          setGithubPrompt(null);
          onOpenChange(false);
        }
      } catch (cause) {
        setError(toAppError(cause).message);
      } finally {
        setPending(false);
      }
      return;
    }

    const link = repoFullName.trim();
    const folder = githubRepoFolder(link);
    if (!folder) {
      setError(strings.errors.repoRequired);
      return;
    }
    let parent = dest.trim();
    if (!parent) {
      // Pregunta siempre al usuario dónde quiere descargar si aún no eligió carpeta.
      const selected = await chooseDownloadFolder();
      if (!selected) return;
      parent = selected;
    }
    const target = joinDestinationPath(parent, folder);
    setPending(true);
    try {
      const added = await api.clone(link, target);
      onAdded(added.project);
      toast.success(strings.toast.projectAdded);
      setRepoFullName("");
      setDest("");
      onOpenChange(false);
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setPending(false);
    }
  }

  const repoFolder = githubRepoFolder(repoFullName);
  const previewTarget =
    dest.trim() && repoFolder ? joinDestinationPath(dest.trim(), repoFolder) : null;

  return (
    <Dialog open={open} onOpenChange={handleOpenChange}>
      <DialogContent className="sm:max-w-lg">
        {githubPrompt ? (
          <>
            <DialogHeader>
              <DialogTitle>{strings.add.createRepoTitle}</DialogTitle>
              <DialogDescription>
                {strings.add.createRepoDescription.replace(
                  "{name}",
                  () => githubPrompt.name,
                )}
              </DialogDescription>
            </DialogHeader>
            <div className="space-y-4">
              {githubConnected === false ? (
                <p role="alert" className="text-[12px] leading-relaxed text-warning">
                  {strings.add.createRepoConnectHint}
                </p>
              ) : null}
              <div className="space-y-1.5">
                <Label htmlFor="new-repo-name" className="text-[11px] text-muted-foreground">
                  {strings.add.repoNameLabel}
                </Label>
                <Input
                  id="new-repo-name"
                  className="h-9 font-mono text-[12px]"
                  value={repoName}
                  disabled={creatingRepo}
                  onChange={(event) => {
                    setRepoName(event.target.value);
                    setError(null);
                  }}
                  autoComplete="off"
                />
              </div>
              <label className="flex items-center gap-2 text-sm text-muted-foreground">
                <input
                  type="checkbox"
                  className="size-4 accent-primary"
                  checked={repoPrivate}
                  disabled={creatingRepo}
                  onChange={(event) => setRepoPrivate(event.target.checked)}
                />
                {strings.add.repoPrivateLabel}
              </label>
            </div>
            {error ? (
              <p role="alert" className="text-sm text-destructive">
                {error}
              </p>
            ) : null}
            <DialogFooter>
              <Button
                type="button"
                variant="ghost"
                disabled={creatingRepo}
                onClick={() => handleOpenChange(false)}
              >
                {strings.add.createRepoSkip}
              </Button>
              <Button
                type="button"
                disabled={
                  creatingRepo ||
                  githubConnected === false ||
                  !repoName.trim()
                }
                onClick={() => void createRepository()}
              >
                {creatingRepo
                  ? strings.common.working
                  : strings.add.createRepoAction}
              </Button>
            </DialogFooter>
          </>
        ) : (
          <>
        <DialogHeader>
          <DialogTitle>{strings.add.title}</DialogTitle>
          <DialogDescription>{strings.add.description}</DialogDescription>
        </DialogHeader>

        <Tabs value={tab} onValueChange={(value) => setTab(value as Tab)}>
          <TabsList className="grid w-full grid-cols-2">
            <TabsTrigger value="local">{strings.add.localTab}</TabsTrigger>
            <TabsTrigger value="clone">{strings.add.cloneTab}</TabsTrigger>
          </TabsList>

          <form className="mt-2 space-y-4" onSubmit={submit}>
            <TabsContent value="local" className="space-y-4">
              <div className="space-y-1.5">
                <Label htmlFor="project-path" className="text-[11px] text-muted-foreground">
                  {strings.add.pathLabel}
                </Label>
                <div className="flex gap-2">
                  <Input
                    id="project-path"
                    className="h-9 font-mono text-[12px]"
                    value={path}
                    placeholder={strings.add.pathPlaceholder}
                    onChange={(event) => setPath(event.target.value)}
                  />
                  <Button
                    type="button"
                    variant="outline"
                    onClick={() => void browseLocal()}
                  >
                    {strings.add.chooseFolder}
                  </Button>
                </div>
              </div>
              <label className="flex items-center gap-2 text-sm text-muted-foreground">
                <input
                  type="checkbox"
                  className="size-4 accent-primary"
                  checked={init}
                  onChange={(event) => setInit(event.target.checked)}
                />
                {strings.add.initLabel}
              </label>
            </TabsContent>

            <TabsContent value="clone" className="space-y-4">
              <p className="text-[12px] leading-relaxed text-muted-foreground">
                {strings.add.cloneHint}
              </p>
              <div className="space-y-1.5">
                <Label htmlFor="repo-full-name" className="text-[11px] text-muted-foreground">
                  {strings.add.repoLabel}
                </Label>
                <Input
                  id="repo-full-name"
                  className="h-9 font-mono text-[12px]"
                  value={repoFullName}
                  placeholder={strings.add.repoPlaceholder}
                  onChange={(event) => setRepoFullName(event.target.value)}
                />
              </div>
              <div className="space-y-1.5">
                <Label htmlFor="repo-dest" className="text-[11px] text-muted-foreground">
                  {strings.add.destLabel}
                </Label>
                <div className="flex gap-2">
                  <Input
                    id="repo-dest"
                    className="h-9 font-mono text-[12px]"
                    value={dest}
                    placeholder={strings.add.destPlaceholder}
                    onChange={(event) => {
                      const value = event.target.value;
                      setDest(value);
                      setError(null);
                    }}
                  />
                  <Button
                    type="button"
                    variant="outline"
                    onClick={() => void chooseDownloadFolder()}
                  >
                    {strings.add.chooseDownloadFolder}
                  </Button>
                </div>
                <p className="text-[11px] leading-relaxed text-muted-foreground">
                  {previewTarget ? (
                    <>
                      {strings.add.downloadPreview}{" "}
                      <code className="break-all font-mono text-[11px] text-foreground">
                        {previewTarget}
                      </code>
                    </>
                  ) : (
                    strings.add.downloadPreviewEmpty
                  )}
                </p>
              </div>
            </TabsContent>

            {error ? (
              <p role="alert" className="text-sm text-destructive">
                {error}
              </p>
            ) : null}

            <DialogFooter>
              <Button
                type="button"
                variant="ghost"
                onClick={() => onOpenChange(false)}
              >
                {strings.common.cancel}
              </Button>
              <Button type="submit" disabled={pending}>
                {pending
                  ? strings.common.working
                  : tab === "local"
                    ? strings.add.submitLocal
                    : strings.add.submitClone}
              </Button>
            </DialogFooter>
          </form>
        </Tabs>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}
