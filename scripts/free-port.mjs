// Libera el puerto de Vite de MlaGIT (6670) antes de arrancar el servidor de
// desarrollo. Vite 8 bloquea un segundo arranque si detecta el lock de otro
// proceso, y los Vite huérfanos de sesiones anteriores son la causa habitual
// del error "Found another Vite dev process for this project".
import { execFileSync } from "node:child_process";

const port = process.argv[2] ?? "6670";

if (process.platform !== "win32") {
  process.exit(0);
}

function listenerPids() {
  try {
    const out = execFileSync("netstat", ["-ano", "-p", "TCP"], {
      encoding: "utf8",
    });
    const pids = new Set();
    for (const line of out.split(/\r?\n/)) {
      if (!line.includes("LISTENING")) continue;
      const parts = line.trim().split(/\s+/);
      const local = parts[1] ?? "";
      if (!local.endsWith(`:${port}`)) continue;
      const pid = parts[parts.length - 1];
      if (/^\d+$/.test(pid) && Number(pid) !== process.pid) pids.add(pid);
    }
    return [...pids];
  } catch {
    return [];
  }
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

let pids = listenerPids();
for (const pid of pids) {
  try {
    execFileSync("taskkill", ["/PID", pid, "/T", "/F"], { stdio: "ignore" });
  } catch {
    // El proceso puede haber terminado entre la consulta y el cierre.
  }
}

// Espera breve a que el puerto quede libre antes de soltar Vite.
for (let attempt = 0; attempt < 10 && listenerPids().length > 0; attempt++) {
  await sleep(200);
}
