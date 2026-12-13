import { toast } from "sonner";

const recent = new Map<string, number>();
const WINDOW_MS = 10_000;

/** Avoids stacking the same query error every polling cycle. */
export function notifyErrorOnce(message: string, key = message) {
  const now = Date.now();
  const last = recent.get(key) ?? 0;
  if (now - last < WINDOW_MS) return;
  recent.set(key, now);
  toast.error(message, { id: `error-${key}` });
}

/** Surfaces opener failures (open path/url) instead of swallowing them. */
export function notifyOpenError(error: unknown) {
  const message =
    typeof error === "string" && error.trim()
      ? error
      : "No se pudo abrir la carpeta o el enlace.";
  toast.error(message);
}
