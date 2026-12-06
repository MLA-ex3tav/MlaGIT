import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type { FileDiff } from "@/lib/bindings";

import { DiffView } from "./DiffView";

const file: FileDiff = {
  path: "a.txt",
  oldPath: null,
  kind: "modified",
  additions: 1,
  deletions: 1,
  binary: false,
  truncated: false,
  hunks: [
    {
      id: 0,
      header: "@@ -1 +1 @@",
      oldStart: 1,
      oldLines: 1,
      newStart: 1,
      newLines: 1,
      lines: [
        { origin: "-", content: "uno" },
        { origin: "+", content: "dos" },
      ],
    },
  ],
};

describe("DiffView", () => {
  it("renderiza las líneas del diff", () => {
    render(<DiffView file={file} />);
    expect(screen.getByText("dos")).toBeInTheDocument();
    expect(screen.getByText("uno")).toBeInTheDocument();
  });

  it("notifica la selección de un hunk", async () => {
    const user = userEvent.setup();
    const onToggleHunk = vi.fn();
    render(
      <DiffView
        file={file}
        selectable
        selectedHunks={new Set()}
        onToggleHunk={onToggleHunk}
        onStageHunks={vi.fn()}
      />,
    );

    await user.click(screen.getByRole("checkbox", { name: /hunk 0/i }));
    expect(onToggleHunk).toHaveBeenCalledWith(0);
  });

  it("no permite stagear sin hunks seleccionados", () => {
    render(
      <DiffView
        file={file}
        selectable
        selectedHunks={new Set()}
        onToggleHunk={vi.fn()}
        onStageHunks={vi.fn()}
      />,
    );
    expect(
      screen.getByRole("button", { name: /preparar hunks/i }),
    ).toBeDisabled();
  });

  it("muestra aviso de binario", () => {
    render(<DiffView file={{ ...file, binary: true, hunks: [] }} />);
    expect(screen.getByText(/archivo binario/i)).toBeInTheDocument();
  });
});
