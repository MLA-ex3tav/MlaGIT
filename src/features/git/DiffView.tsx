import { Button } from "@/components/ui/button";
import type { FileDiff } from "@/lib/bindings";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

type DiffViewProps = {
  file: FileDiff;
  selectable?: boolean;
  selectedHunks?: Set<number>;
  onToggleHunk?: (id: number) => void;
  onStageHunks?: () => void;
  staging?: boolean;
};

export function DiffView({
  file,
  selectable = false,
  selectedHunks = new Set<number>(),
  onToggleHunk,
  onStageHunks,
  staging = false,
}: DiffViewProps) {
  return (
    <div className="space-y-3">
      <div className="flex items-center justify-between gap-3">
        <div className="min-w-0">
          <p className="truncate font-mono text-sm">{file.path}</p>
          <p className="text-[11.5px] text-muted-foreground">
            <span className="text-success">+{file.additions}</span>{" "}
            <span className="text-destructive">-{file.deletions}</span>
          </p>
        </div>
        {selectable && onStageHunks ? (
          <Button
            size="sm"
            onClick={onStageHunks}
            disabled={selectedHunks.size === 0 || staging}
          >
            {staging
              ? strings.common.working
              : `${strings.changes.stageHunks} (${selectedHunks.size})`}
          </Button>
        ) : null}
      </div>

      {file.binary ? (
        <p className="rounded-md border border-border/70 bg-muted/30 p-3 text-[12.5px] text-muted-foreground">
          {strings.changes.binary}
        </p>
      ) : null}

      <div className="overflow-hidden rounded-md border border-border/70">
        {file.hunks.map((hunk) => (
          <div key={hunk.id}>
            <div className="flex items-center gap-2 border-b border-border/70 bg-muted/40 px-3 py-1.5">
              {selectable ? (
                <input
                  type="checkbox"
                  className="size-3.5 accent-primary"
                  aria-label={`Hunk ${hunk.id}`}
                  checked={selectedHunks.has(hunk.id)}
                  onChange={() => onToggleHunk?.(hunk.id)}
                />
              ) : null}
              <span className="font-mono text-xs text-muted-foreground">
                {hunk.header}
              </span>
            </div>
            <div className="overflow-x-auto">
              {hunk.lines.map((line, index) => (
                <div
                  key={`${hunk.id}-${index}`}
                  className={cn(
                    "flex min-w-full whitespace-pre px-3 font-mono text-xs leading-5",
                    line.origin === "+" && "bg-success/10 text-success",
                    line.origin === "-" && "bg-destructive/10 text-destructive",
                    line.origin === " " && "text-muted-foreground",
                  )}
                >
                  <span className="mr-2 w-3 shrink-0 select-none opacity-70">
                    {line.origin === " " ? "" : line.origin}
                  </span>
                  <span>{line.content}</span>
                </div>
              ))}
            </div>
          </div>
        ))}
        {file.hunks.length === 0 && !file.binary ? (
          <p className="p-3 text-sm text-muted-foreground">
            {strings.changes.noChanges}
          </p>
        ) : null}
      </div>

      {file.truncated ? (
        <p className="text-[11px] text-warning">{strings.changes.truncated}</p>
      ) : null}
    </div>
  );
}
