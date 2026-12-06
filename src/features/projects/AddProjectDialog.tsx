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
};

type Tab = "local" | "clone";

export function AddProjectDialog({
  open,
  onOpenChange,
  onAdded,
}: AddProjectDialogProps) {
  const [tab, setTab] = useState<Tab>("local");
  const [path, setPath] = useState("");
  const [init, setInit] = useState(false);
  const [repoFullName, setRepoFullName] = useState("");
  const [dest, setDest] = useState("");
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function browse(target: "local" | "clone") {
    try {
      const selected = await openDialog({
        directory: true,
        multiple: false,
        title: strings.add.chooseFolder,
      });
      if (typeof selected === "string") {
        if (target === "local") setPath(selected);
        else setDest(selected);
      }
    } catch (cause) {
      setError(toAppError(cause).message);
    }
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
        onOpenChange(false);
      } catch (cause) {
        setError(toAppError(cause).message);
      } finally {
        setPending(false);
      }
      return;
    }

    if (!repoFullName.trim().includes("/")) {
      setError(strings.errors.repoRequired);
      return;
    }
    if (!dest.trim()) {
      setError(strings.errors.destRequired);
      return;
    }
    setPending(true);
    try {
      const added = await api.clone(repoFullName.trim(), dest.trim());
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

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{strings.add.title}</DialogTitle>
          <DialogDescription>{strings.add.description}</DialogDescription>
        </DialogHeader>

        <Tabs value={tab} onValueChange={(value) => setTab(value as Tab)}>
          <TabsList>
            <TabsTrigger value="local">{strings.add.localTab}</TabsTrigger>
            <TabsTrigger value="clone">{strings.add.cloneTab}</TabsTrigger>
          </TabsList>

          <form className="mt-2 space-y-4" onSubmit={submit}>
            <TabsContent value="local" className="space-y-4">
              <div className="space-y-2">
                <Label htmlFor="project-path">{strings.add.pathLabel}</Label>
                <div className="flex gap-2">
                  <Input
                    id="project-path"
                    value={path}
                    placeholder={strings.add.pathPlaceholder}
                    onChange={(event) => setPath(event.target.value)}
                  />
                  <Button
                    type="button"
                    variant="outline"
                    onClick={() => void browse("local")}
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
              <div className="space-y-2">
                <Label htmlFor="repo-full-name">{strings.add.repoLabel}</Label>
                <Input
                  id="repo-full-name"
                  value={repoFullName}
                  placeholder={strings.add.repoPlaceholder}
                  onChange={(event) => setRepoFullName(event.target.value)}
                />
              </div>
              <div className="space-y-2">
                <Label htmlFor="repo-dest">{strings.add.destLabel}</Label>
                <div className="flex gap-2">
                  <Input
                    id="repo-dest"
                    value={dest}
                    placeholder={strings.add.destPlaceholder}
                    onChange={(event) => setDest(event.target.value)}
                  />
                  <Button
                    type="button"
                    variant="outline"
                    onClick={() => void browse("clone")}
                  >
                    {strings.add.chooseFolder}
                  </Button>
                </div>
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
      </DialogContent>
    </Dialog>
  );
}
