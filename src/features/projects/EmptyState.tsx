import { FolderGit2Icon } from "lucide-react";

import { Button } from "@/components/ui/button";
import { strings } from "@/lib/strings";

export function EmptyState({ onAdd }: { onAdd: () => void }) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-3 p-8 text-center">
      <div className="rounded-full border bg-muted/40 p-4">
        <FolderGit2Icon className="size-8 text-muted-foreground" />
      </div>
      <h2 className="font-heading text-xl font-semibold">
        {strings.empty.title}
      </h2>
      <p className="max-w-sm text-sm text-muted-foreground">
        {strings.empty.body}
      </p>
      <Button onClick={onAdd}>{strings.empty.action}</Button>
    </div>
  );
}
