import type { IconType } from "react-icons";
import {
  SiAstro,
  SiCapacitor,
  SiCloudflare,
  SiElectron,
  SiExpo,
  SiFlutter,
  SiFlydotio,
  SiGatsby,
  SiGithub,
  SiNetlify,
  SiNextdotjs,
  SiNodedotjs,
  SiNuxt,
  SiReact,
  SiRemix,
  SiRust,
  SiSupabase,
  SiSvelte,
  SiTauri,
  SiVercel,
  SiVite,
} from "react-icons/si";

import type { ProviderId } from "@/lib/bindings";
import { cn } from "@/lib/utils";

const providerIcons: Record<ProviderId, IconType> = {
  vercel: SiVercel,
  netlify: SiNetlify,
  cloudflare: SiCloudflare,
  supabase: SiSupabase,
  fly: SiFlydotio,
};

const frameworkIcons: Record<string, IconType> = {
  tauri: SiTauri,
  electron: SiElectron,
  capacitor: SiCapacitor,
  expo: SiExpo,
  "react-native": SiReact,
  flutter: SiFlutter,
  next: SiNextdotjs,
  nuxt: SiNuxt,
  astro: SiAstro,
  sveltekit: SiSvelte,
  remix: SiRemix,
  gatsby: SiGatsby,
  vite: SiVite,
  node: SiNodedotjs,
  rust: SiRust,
};

export function ProviderIcon({
  provider,
  className,
}: {
  provider: ProviderId;
  className?: string;
}) {
  const Icon = providerIcons[provider];
  return Icon ? (
    <Icon aria-hidden className={cn("size-4 shrink-0", className)} />
  ) : null;
}

export function FrameworkIcon({
  framework,
  className,
}: {
  framework?: string | null;
  className?: string;
}) {
  if (!framework) return null;
  const Icon = frameworkIcons[framework];
  return Icon ? (
    <Icon aria-hidden className={cn("size-4 shrink-0", className)} />
  ) : null;
}

export function GithubLogo({ className }: { className?: string }) {
  return <SiGithub aria-hidden className={cn("size-4 shrink-0", className)} />;
}
