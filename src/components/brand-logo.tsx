import logo from "@/assets/logo.png";
import { cn } from "@/lib/utils";

/** Logo de MlaGIT. La imagen ya trae su propio marco y fondo. */
export function BrandLogo({ className }: { className?: string }) {
  return (
    <img
      src={logo}
      alt=""
      aria-hidden
      draggable={false}
      className={cn("size-5 shrink-0 select-none", className)}
    />
  );
}
