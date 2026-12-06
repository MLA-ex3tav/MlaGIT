import type { ProviderId } from "@/lib/bindings";

export const providerLabels: Record<ProviderId, string> = {
  vercel: "Vercel",
  firebase: "Firebase",
  netlify: "Netlify",
  cloudflare: "Cloudflare",
  supabase: "Supabase",
  fly: "Fly.io",
};

export function compactPath(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.slice(-2).join("/");
}

export function repoSegment(
  owner: string | null | undefined,
  repo: string | null | undefined,
): string | null {
  return owner && repo ? `${owner}/${repo}` : null;
}

export function formatDateTime(value: string | number): string {
  const date = typeof value === "number" ? new Date(value * 1000) : new Date(value);
  if (Number.isNaN(date.getTime())) return String(value);
  return date.toLocaleString("es-ES", {
    dateStyle: "medium",
    timeStyle: "short",
  });
}
