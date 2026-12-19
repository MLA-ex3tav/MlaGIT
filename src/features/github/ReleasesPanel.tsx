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
  const [formOpen, setFormOpen] = useState(false);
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
      setFormOpen(false);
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
    <div className="h-full overflow-auto">
      <div className="w-full animate-enter px-6 py-6 xl:px-8">
        <div className="flex items-center justify-between gap-4 pb-1">
          <span className="font-mono text-[11px] tabular-nums text-muted-foreground">
            {releases.data
              ? `${releases.data.length} ${releases.data.length === 1 ? "release" : "releases"}`
              : ""}
          </span>
          <Button
            size="xs"
            variant={formOpen ? "ghost" : "default"}
            onClick={() => setFormOpen((open) => !open)}
          >
            {formOpen ? strings.common.close : strings.github.newRelease}
          </Button>
        </div>

        {formOpen ? (
          <form
            className="space-y-3 border-b border-border/70 py-5"
            onSubmit={submit}
          >
            <div className="grid gap-3 sm:grid-cols-2">
              <div className="space-y-1.5">
                <Label
                  htmlFor="release-tag"
                  className="text-[11px] text-muted-foreground"
                >
                  {strings.github.tagField}
                </Label>
                <Input
                  id="release-tag"
                  className="h-9 font-mono"
                  value={tag}
                  placeholder="v1.0.0"
                  onChange={(event) => setTag(event.target.value)}
                />
              </div>
              <div className="space-y-1.5">
                <Label
                  htmlFor="release-name"
                  className="text-[11px] text-muted-foreground"
                >
                  {strings.github.nameField}
                </Label>
                <Input
                  id="release-name"
                  className="h-9"
                  value={name}
                  onChange={(event) => setName(event.target.value)}
                />
              </div>
            </div>

            <div className="space-y-1.5">
              <Label
                htmlFor="release-body"
                className="text-[11px] text-muted-foreground"
              >
                {strings.github.notesField}
              </Label>
              <textarea
                id="release-body"
                className="min-h-20 w-full resize-y rounded-md border border-input bg-background/40 p-2.5 text-[13px] leading-relaxed outline-none transition-colors focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/25"
                value={body}
                onChange={(event) => setBody(event.target.value)}
              />
            </div>

            <div className="flex items-center justify-between gap-2">
              <label className="flex items-center gap-2 text-[11.5px] text-muted-foreground">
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
              <p role="alert" className="text-[12.5px] text-destructive">
                {error}
              </p>
            ) : null}
          </form>
        ) : null}

        {releases.isLoading ? <LoadingState className="py-6" /> : null}
        {releases.isError ? (
          <ErrorState
            error={releases.error}
            onRetry={() => void releases.refetch()}
            className="my-4"
          />
        ) : null}

        {releases.data && releases.data.length === 0 ? (
          <p className="py-8 text-[13px] text-muted-foreground">
            {strings.github.noReleases}
          </p>
        ) : null}

        <ul className="mt-3 divide-y divide-border/70 rounded-xl border border-border bg-card px-4 empty:hidden">
          {releases.data?.map((release) => (
            <li
              key={release.tag}
              className="flex flex-wrap items-center gap-2.5 py-3"
            >
              <span className="font-mono text-[12.5px]">{release.tag}</span>
              <span className="min-w-0 flex-1 truncate text-[12.5px]">
                {release.name ?? ""}
              </span>
              {release.draft ? (
                <span className="text-[10.5px] text-muted-foreground">
                  {strings.github.draft}
                </span>
              ) : null}
              {release.prerelease ? (
                <span className="text-[10.5px] text-muted-foreground">
                  pre
                </span>
              ) : null}
              <span className="font-mono text-[10.5px] text-muted-foreground">
                {formatDateTime(release.createdAt)}
              </span>
              <Button
                size="xs"
                variant="ghost"
                className="text-muted-foreground hover:text-foreground"
                onClick={() => void openUrl(release.url)}
              >
                {strings.github.open}
              </Button>
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}
