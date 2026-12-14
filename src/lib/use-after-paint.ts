import { useEffect, useState } from "react";

/**
 * Devuelve `false` en el primer render y `true` cuando el navegador queda
 * libre tras el primer pintado (requestIdleCallback o, si no existe,
 * setTimeout 0). Sirve para montar paneles secundarios sin retrasar el
 * arranque de la vista principal.
 */
export function useAfterPaint(enabled = true): boolean {
  const [ready, setReady] = useState(!enabled);

  useEffect(() => {
    if (!enabled) return;
    let cancelled = false;
    const done = () => {
      if (!cancelled) setReady(true);
    };
    const idle =
      typeof window.requestIdleCallback === "function"
        ? window.requestIdleCallback(done, { timeout: 500 })
        : window.setTimeout(done, 0);
    return () => {
      cancelled = true;
      if (typeof window.cancelIdleCallback === "function") {
        window.cancelIdleCallback(idle);
      } else {
        window.clearTimeout(idle);
      }
    };
  }, [enabled]);

  return ready;
}
