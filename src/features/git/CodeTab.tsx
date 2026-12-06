import { useState } from "react";
import {
  FileTextIcon,
  GitBranchIcon,
  HistoryIcon,
} from "lucide-react";

import type { Project } from "@/lib/bindings";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

import { BranchesTab } from "./BranchesTab";
import { ChangesTab } from "./ChangesTab";
import { HistoryTab } from "./HistoryTab";

type Section = "changes" | "history" | "branches";

const sections = [
  { id: "changes" as const, label: strings.tabs.changes, icon: FileTextIcon },
  { id: "history" as const, label: strings.tabs.history, icon: HistoryIcon },
  { id: "branches" as const, label: strings.tabs.branches, icon: GitBranchIcon },
];

export function CodeTab({ project }: { project: Project }) {
  const [section, setSection] = useState<Section>("changes");

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <div
        role="tablist"
        aria-label="Código"
        className="flex shrink-0 gap-1 border-b px-3 py-2"
      >
        {sections.map((item) => (
          <button
            key={item.id}
            type="button"
            role="tab"
            aria-selected={section === item.id}
            onClick={() => setSection(item.id)}
            className={cn(
              "flex items-center gap-1.5 rounded-md px-2.5 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent",
              section === item.id && "bg-accent text-foreground",
            )}
          >
            <item.icon className="size-3.5" />
            {item.label}
          </button>
        ))}
      </div>

      <div className="min-h-0 flex-1 overflow-hidden">
        {section === "changes" ? <ChangesTab project={project} /> : null}
        {section === "history" ? <HistoryTab project={project} /> : null}
        {section === "branches" ? <BranchesTab project={project} /> : null}
      </div>
    </div>
  );
}
