import { Tabs } from "@base-ui/react/tabs";
import {
  FileTextIcon,
  GitBranchIcon,
  HistoryIcon,
} from "lucide-react";

import type { Project } from "@/lib/bindings";
import { strings } from "@/lib/strings";

import { BranchesTab } from "./BranchesTab";
import { ChangesTab } from "./ChangesTab";
import { HistoryTab } from "./HistoryTab";

const sections = [
  { id: "changes", label: strings.tabs.changes, icon: FileTextIcon, Panel: ChangesTab },
  { id: "history", label: strings.tabs.history, icon: HistoryIcon, Panel: HistoryTab },
  { id: "branches", label: strings.tabs.branches, icon: GitBranchIcon, Panel: BranchesTab },
];

export function CodeTab({ project }: { project: Project }) {
  return (
    <Tabs.Root defaultValue="changes" className="flex h-full flex-col overflow-hidden">
      <Tabs.List aria-label={strings.tabs.code} className="relative flex shrink-0 gap-1 overflow-x-auto border-b border-border/80 px-6 xl:px-8">
        {sections.map(({ id, label, icon: Icon }) => (
          <Tabs.Tab
            key={id}
            value={id}
            className="flex items-center gap-1.5 rounded-t-md shrink-0 px-3 py-2.5 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent/50 hover:text-foreground focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring data-active:text-primary"
          >
            <Icon aria-hidden="true" className="size-3.5" />
            {label}
          </Tabs.Tab>
        ))}
        <Tabs.Indicator className="workspace-indicator" />
      </Tabs.List>
      {sections.map(({ id, Panel }) => (
        <Tabs.Panel key={id} value={id} className="workspace-panel">
          <Panel project={project} />
        </Tabs.Panel>
      ))}
    </Tabs.Root>
  );
}
