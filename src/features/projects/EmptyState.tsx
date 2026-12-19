import { PlusIcon } from "lucide-react";

import { BrandLogo } from "@/components/brand-logo";
import { Button } from "@/components/ui/button";
import { strings } from "@/lib/strings";

function BranchGraph() {
  return (
    <svg
      viewBox="0 0 300 260"
      fill="none"
      role="img"
      aria-label="Grafo de commits con tres ramas"
      className="animate-enter w-full max-w-[340px] text-primary"
    >
      <g
        stroke="currentColor"
        strokeOpacity="0.42"
        strokeWidth="1.4"
        strokeLinecap="round"
      >
        <path d="M62 36v194" />
        <path d="M62 104h44a18 18 0 0 1 18 18v108" />
        <path d="M62 152h96a18 18 0 0 1 18 18v60" />
      </g>

      <g
        fill="var(--background)"
        stroke="currentColor"
        strokeOpacity="0.75"
        strokeWidth="1.4"
      >
        <circle cx="62" cy="62" r="4" />
        <circle cx="62" cy="104" r="4" />
        <circle cx="62" cy="196" r="4" />
        <circle cx="62" cy="230" r="4" />
        <circle cx="124" cy="122" r="4" />
        <circle cx="124" cy="174" r="4" />
        <circle cx="124" cy="230" r="4" />
        <circle cx="176" cy="170" r="4" />
        <circle cx="176" cy="230" r="4" />
      </g>

      <circle cx="62" cy="152" r="11" fill="var(--ring)" opacity="0.13" />
      <circle
        cx="62"
        cy="152"
        r="5.5"
        fill="var(--ring)"
        stroke="var(--background)"
        strokeWidth="2"
      />

      <g
        fill="var(--muted-foreground)"
        fontSize="10"
        letterSpacing="0.04em"
      >
        <text x="80" y="47" style={{ fontFamily: "var(--font-mono)" }}>
          main
        </text>
        <text x="134" y="108" style={{ fontFamily: "var(--font-mono)" }}>
          release
        </text>
        <text x="186" y="156" style={{ fontFamily: "var(--font-mono)" }}>
          feature
        </text>
      </g>
    </svg>
  );
}

export function EmptyState({ onAdd }: { onAdd: () => void }) {
  return (
    <div className="flex h-full items-center justify-center overflow-auto px-6 py-10">
      <div className="grid w-full max-w-4xl items-center gap-12 lg:grid-cols-[minmax(0,1fr)_minmax(0,0.85fr)]">
        <div className="animate-enter">
          <p className="flex items-center gap-2 text-[11px] text-muted-foreground">
            <BrandLogo className="size-4" />
            Git real sobre tu disco
          </p>
          <h2 className="mt-5 max-w-md text-balance font-heading text-[38px] leading-[1.06] sm:text-[44px]">
            {strings.empty.title}
          </h2>
          <p className="mt-4 max-w-[42ch] text-sm leading-relaxed text-muted-foreground">
            {strings.empty.body}
          </p>
          <Button size="lg" className="mt-7 gap-2" onClick={onAdd}>
            <PlusIcon />
            {strings.empty.action}
          </Button>
        </div>

        <div className="hidden justify-center lg:flex">
          <BranchGraph />
        </div>
      </div>
    </div>
  );
}
