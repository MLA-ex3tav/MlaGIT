import { useState, type FormEvent } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ErrorState, LoadingState } from "@/components/state";
import { api } from "@/lib/api";
import type { CreateRelease_Deserialize, Project } from "@/lib/bindings";
import { formatDateTime } from "@/lib/format";
import { strings } from "@/lib/strings";

import { useGithubAction, useReleases } from "./hooks";

export function ReleasesPanel({ project }: { project: Project }) {
  const releases = useReleases(project.id);
  const [tag, setTag] = useState("");
  const [name, setName] = useState("");
  const [body, setBody] = useState("");
  const [draft, setDraft] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const create = useGithubAction(
    (input: CreateRelease_Deserialize) =>
      api.githubCreateRelease(project.id, input),
    () => {
      toast.success(strings.github.createdRelease);
      setTag("");
      setName("");
      setBody("");
      setDraft(false);
    },
  );

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!tag.trim()) {
      setError(strings.errors.releaseTagRequired);
      return;
    }
    setError(null);
    create.mutate({
      tag: tag.trim(),
      name: name.trim() || null,
      body: body.trim() || null,
      draft,
    });
  }

  return (
    <div className="h-full overflow-auto p-4">
      <form
        className="mb-5 space-y-2 rounded-lg border p-3"
        onSubmit={submit}
      >
        <h2 className="text-sm font-medium">{strings.github.newRelease}</h2>
        <div className="grid gap-2 sm:grid-cols-2">
          <div className="space-y-1">
            <Label htmlFor="release-tag">{strings.github.tagField}</Label>
            <Input
              id="release-tag"
              value={tag}
              placeholder="v1.0.0"
              onChange={(event) => setTag(event.target.value)}
            />
          </div>
          <div className="space-y-1">
            <Label htmlFor="release-name">{strings.github.nameField}</Label>
            <Input
              id="release-name"
              value={name}
              onChange={(event) => setName(event.target.value)}
            />
          </div>
        </div>
        <div className="space-y-1">
          <Label htmlFor="release-body">{strings.github.notesField}</Label>
          <textarea
            id="release-body"
            className="min-h-20 w-full resize-y rounded-md border bg-background p-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring"
            value={body}
            onChange={(event) => setBody(event.target.value)}
          />
        </div>
        <div className="flex items-center justify-between gap-2">
          <label className="flex items-center gap-2 text-xs text-muted-foreground">
            <input
              type="checkbox"
              className="size-3.5 accent-primary"
              checked={draft}
              onChange={(event) => setDraft(event.target.checked)}
            />
            {strings.github.draft}
          </label>
          <Button type="submit" size="sm" disabled={create.isPending}>
            {create.isPending
              ? strings.common.working
              : strings.github.create}
          </Button>
        </div>
        {error ? (
          <p role="alert" className="text-sm text-destructive">
            {error}
          </p>
        ) : null}
      </form>

      {releases.isLoading ? <LoadingState /> : null}
      {releases.isError ? (
        <ErrorState
          error={releases.error}
          onRetry={() => void releases.refetch()}
          className="mb-3"
        />
      ) : null}

      {releases.data && releases.data.length === 0 ? (
        <p className="text-sm text-muted-foreground">
          {strings.github.noReleases}
        </p>
      ) : null}

      <ul className="space-y-1">
        {releases.data?.map((release) => (
          <li
            key={release.tag}
            className="flex flex-wrap items-center gap-2 rounded-md border px-3 py-2"
          >
            <span className="font-mono text-sm">{release.tag}</span>
            <span className="min-w-0 flex-1 truncate text-sm">
              {release.name ?? ""}
            </span>
            {release.draft ? (
              <span className="rounded-full border px-2 py-0.5 text-[10px] uppercase text-muted-foreground">
                {strings.github.draft}
              </span>
            ) : null}
            {release.prerelease ? (
              <span className="rounded-full border px-2 py-0.5 text-[10px] uppercase text-muted-foreground">
                pre
              </span>
            ) : null}
            <span className="text-xs text-muted-foreground">
              {formatDateTime(release.createdAt)}
            </span>
            <Button
              size="xs"
              variant="ghost"
              onClick={() => void openUrl(release.url)}
            >
              {strings.github.open}
            </Button>
          </li>
        ))}
      </ul>
    </div>
  );
}
