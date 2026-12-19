import type { ProviderId } from "@/lib/bindings";

export const providerLabels: Record<ProviderId, string> = {
  vercel: "Vercel",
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

export function formatDateTime(value: string | number, withSeconds = false): string {
  const date = typeof value === "number" ? new Date(value * 1000) : new Date(value);
  if (Number.isNaN(date.getTime())) return String(value);
  return date.toLocaleString("es-ES", {
    dateStyle: "medium",
    timeStyle: withSeconds ? "medium" : "short",
  });
}

export const providerTokenUrls: Record<ProviderId, string> = {
  vercel: "https://vercel.com/account/tokens",
  netlify: "https://app.netlify.com/user/applications#personal-access-tokens",
  cloudflare: "https://dash.cloudflare.com/profile/api-tokens",
  supabase: "https://supabase.com/dashboard/account/tokens",
  fly: "https://fly.io/user/personal_access_tokens",
};

export const GITHUB_TOKEN_URL =
  "https://github.com/settings/tokens/new?scopes=repo,workflow,read:org&description=MlaGIT";

export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}
