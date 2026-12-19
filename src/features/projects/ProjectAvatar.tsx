import { cn } from "@/lib/utils";

export function projectInitials(name: string): string {
  const parts = name.match(/[A-Z]+(?=[A-Z][a-z]|\b)|[A-Z]?[a-z]+|\d+/g);
  return parts && parts.length > 1
    ? parts[0][0] + parts[parts.length - 1][0]
    : name.slice(0, 2);
}

type ProjectAvatarProps = {
  name: string;
  logo?: string | null;
  active?: boolean;
  className?: string;
};

/**
 * Project mark used in the sidebar: the logo found inside the project when it
 * exists, otherwise the project initials.
 */
export function ProjectAvatar({
  name,
  logo,
  active = false,
  className,
}: ProjectAvatarProps) {
  const base = cn(
    "grid size-8 shrink-0 place-items-center overflow-hidden rounded-lg transition-colors",
    className,
  );

  if (logo) {
    return (
      <span className={cn(base, "bg-card/60")}>
        <img
          src={logo}
          alt=""
          loading="lazy"
          decoding="async"
          className="size-full object-contain"
        />
      </span>
    );
  }

  return (
    <span
      aria-hidden="true"
      className={cn(
        base,
        "text-[11px] font-semibold uppercase tracking-tight",
        active
          ? "bg-sidebar-accent/70 text-foreground"
          : "bg-card/60 text-muted-foreground",
      )}
    >
      {projectInitials(name)}
    </span>
  );
}
