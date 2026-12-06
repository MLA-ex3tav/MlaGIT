export type VersionKind = "patch" | "minor" | "major";

export function parseVersion(
  raw: string | null | undefined,
): [number, number, number] | null {
  if (!raw) return null;
  const core = raw
    .trim()
    .replace(/^v/i, "")
    .split(/[-+]/)[0];
  const parts = core.split(".").map((part) => Number.parseInt(part, 10));
  if (parts.length < 2 || parts.some((part) => Number.isNaN(part) || part < 0)) {
    return null;
  }
  return [parts[0], parts[1] ?? 0, parts[2] ?? 0];
}

export function bumpVersion(
  raw: string | null | undefined,
  kind: VersionKind,
): string | null {
  const parsed = parseVersion(raw);
  if (!parsed) return null;
  let [major, minor, patch] = parsed;
  if (kind === "major") {
    major += 1;
    minor = 0;
    patch = 0;
  } else if (kind === "minor") {
    minor += 1;
    patch = 0;
  } else {
    patch += 1;
  }
  return `${major}.${minor}.${patch}`;
}
