import { useMemo } from "react";
import QRCode from "qrcode";

import { cn } from "@/lib/utils";

/**
 * Renderiza un código QR nítido en SVG con margen blanco (quiet zone)
 * de forma síncrona y sin canvas ni HTML crudo.
 */
export function QrCode({
  value,
  size = 168,
  label,
  className,
}: {
  value: string;
  size?: number;
  label: string;
  className?: string;
}) {
  const { modules, count } = useMemo(() => {
    const qr = QRCode.create(value, { errorCorrectionLevel: "M" });
    return {
      modules: qr.modules,
      count: qr.modules.size,
    };
  }, [value]);

  const margin = 3;
  const viewSize = count + margin * 2;
  const path = useMemo(() => {
    const commands: string[] = [];
    for (let row = 0; row < count; row += 1) {
      for (let col = 0; col < count; col += 1) {
        if (modules.get(row, col)) {
          commands.push(`M${col + margin},${row + margin}h1v1h-1z`);
        }
      }
    }
    return commands.join("");
  }, [modules, count]);

  return (
    <div
      className={cn(
        "inline-flex items-center justify-center rounded-lg border border-border bg-white p-2 shadow-xs",
        className,
      )}
    >
      <svg
        role="img"
        aria-label={label}
        width={size}
        height={size}
        viewBox={`0 0 ${viewSize} ${viewSize}`}
        shapeRendering="crispEdges"
      >
        <rect width={viewSize} height={viewSize} fill="#ffffff" />
        <path d={path} fill="#111111" />
      </svg>
    </div>
  );
}
