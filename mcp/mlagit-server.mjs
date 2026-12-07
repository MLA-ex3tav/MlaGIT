#!/usr/bin/env node
/**
 * MCP server for MlaGIT.
 *
 * It talks to the running MlaGIT Tauri app through the WebView2 CDP endpoint
 * (127.0.0.1:9222) and exposes its commands as MCP tools.
 *
 * Start the app with:
 *   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=9222"
 *   npm run tauri dev
 */
import readline from "node:readline";

const CDP_URL = "http://127.0.0.1:9222/json";
const SERVER = { name: "mlagit", version: "0.1.0" };
const START_HINT =
  "MlaGIT no está abierto con CDP en 127.0.0.1:9222. Inicia la app con mcp/start-mlagit.ps1 o con: $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9222'; npm run tauri dev";

const INSTRUCTIONS = `MlaGIT es una app Tauri para gestionar proyectos, Git, GitHub, builds y deploys.
Este MCP llama a sus comandos internos. Requiere la app abierta con CDP en 127.0.0.1:9222.
Usa list_projects para descubrir proyectos; en el resto, "project" acepta nombre, ruta o id.
publish_build compila (puede tardar) y publish_release publica en GitHub: son acciones reales.
Antes de publicar revisa publish_info, last_version y simulate_update.`;

async function cdpPage() {
  let response;
  try {
    response = await fetch(CDP_URL);
  } catch {
    throw new Error(START_HINT);
  }
  if (!response.ok) throw new Error(`${START_HINT} (HTTP ${response.status})`);

  const targets = await response.json();
  const pages = targets.filter(
    (target) => target.type === "page" && !target.url.startsWith("devtools://"),
  );
  const page =
    pages.find((target) => target.url.includes("localhost:6670")) ??
    pages.find((target) => target.url.includes("tauri")) ??
    pages[0];
  if (!page?.webSocketDebuggerUrl) throw new Error(START_HINT);
  return page;
}

function evaluate(wsUrl, expression, timeoutMs = 2 * 60 * 60 * 1000) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(wsUrl);
    let settled = false;
    const timer = setTimeout(() => {
      finish(new Error("La llamada a MlaGIT superó el tiempo máximo."));
    }, timeoutMs);

    const finish = (error, value) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      try {
        ws.close();
      } catch {
        /* ignore */
      }
      if (error) reject(error);
      else resolve(value);
    };

    ws.onopen = () => {
      ws.send(
        JSON.stringify({
          id: 1,
          method: "Runtime.evaluate",
          params: {
            expression,
            awaitPromise: true,
            returnByValue: true,
            userGesture: true,
          },
        }),
      );
    };

    ws.onmessage = (event) => {
      const message = JSON.parse(event.data);
      if (message.id !== 1) return;
      if (message.result?.exceptionDetails) {
        finish(
          new Error(
            message.result.exceptionDetails.exception?.description ??
              message.result.exceptionDetails.text ??
              "Error de CDP",
          ),
        );
        return;
      }
      finish(null, message.result?.result?.value);
    };

    ws.onerror = () => finish(new Error(START_HINT));
  });
}

async function tauri(command, args = {}) {
  const page = await cdpPage();
  const expression = `(async () => {
    try {
      const value = await window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)});
      return { ok: true, value };
    } catch (error) {
      return { ok: false, error };
    }
  })()`;

  const result = await evaluate(page.webSocketDebuggerUrl, expression);
  if (!result || result.ok !== true) {
    const error = result?.error ?? {};
    const message = error.message || "MlaGIT rechazó la petición";
    const details = error.details ? ` (${error.details})` : "";
    throw new Error(`${message}${details}`);
  }
  return result.value;
}

async function listProjects() {
  return tauri("projects_list");
}

async function resolveProject(selector) {
  if (!selector || typeof selector !== "string") {
    throw new Error(
      "Falta 'project' (nombre, ruta o id). Usa list_projects para verlos.",
    );
  }

  const projects = await listProjects();
  const byId = projects.find((project) => project.id === selector);
  if (byId) return byId;

  const lower = selector.toLowerCase();
  const exact = projects.filter(
    (project) =>
      project.name?.toLowerCase() === lower ||
      project.path?.toLowerCase() === lower,
  );
  if (exact.length === 1) return exact[0];

  const matches = projects.filter(
    (project) =>
      project.name?.toLowerCase().includes(lower) ||
      project.path?.toLowerCase().includes(lower),
  );
  if (matches.length === 1) return matches[0];
  if (matches.length === 0) {
    throw new Error(`No se encontró ningún proyecto para '${selector}'.`);
  }
  throw new Error(
    `Varios proyectos coinciden: ${matches
      .map((project) => `${project.name} (${project.id})`)
      .join(", ")}. Usa el id.`,
  );
}

function noArgs() {
  return { type: "object", properties: {}, additionalProperties: false };
}

function projectArgs(extra = {}, required = ["project"]) {
  return {
    type: "object",
    properties: {
      project: {
        type: "string",
        description: "Nombre, ruta o id del proyecto.",
      },
      ...extra,
    },
    required,
    additionalProperties: false,
  };
}

const TOOLS = [
  {
    name: "status",
    description:
      "Comprueba que MlaGIT está abierto con CDP y lista los proyectos.",
    inputSchema: noArgs(),
    handler: async () => {
      const projects = await listProjects();
      return {
        app: "connected",
        cdp: CDP_URL,
        projects: projects.map((project) => ({
          id: project.id,
          name: project.name,
          path: project.path,
        })),
      };
    },
  },
  {
    name: "list_projects",
    description: "Lista los proyectos registrados en MlaGIT.",
    inputSchema: noArgs(),
    handler: async () => listProjects(),
  },
  {
    name: "publish_info",
    description:
      "Framework, versión, comando de build, firma y última compilación de un proyecto.",
    inputSchema: projectArgs(),
    handler: async ({ project }) => {
      const resolved = await resolveProject(project);
      return tauri("publish_info", { projectId: resolved.id });
    },
  },
  {
    name: "last_version",
    description:
      "Última versión publicada (GitHub o tag local) del proyecto.",
    inputSchema: projectArgs(),
    handler: async ({ project }) => {
      const resolved = await resolveProject(project);
      return tauri("publish_last_version", { projectId: resolved.id });
    },
  },
  {
    name: "simulate_update",
    description:
      "Simula la actualización: lee latest.json, compara la versión instalada, descarga el instalador y verifica la firma. No instala nada.",
    inputSchema: projectArgs(),
    handler: async ({ project }) => {
      const resolved = await resolveProject(project);
      return tauri("publish_simulate_update", { projectId: resolved.id });
    },
  },
  {
    name: "build",
    description:
      "Compila el proyecto. Si se indica version, la escribe en package.json/tauri.conf.json/Cargo.toml/Gradle/pubspec antes de compilar. Puede tardar.",
    inputSchema: projectArgs({
      version: {
        type: "string",
        description: "Versión a compilar, por ejemplo 1.0.5. Opcional.",
      },
    }),
    handler: async ({ project, version }) => {
      const resolved = await resolveProject(project);
      return tauri("publish_build", {
        projectId: resolved.id,
        version: version ?? null,
      });
    },
  },
  {
    name: "release",
    description:
      "Publica en GitHub: crea o reutiliza la release del tag, sube los artefactos del último build y latest.json. Acción real.",
    inputSchema: projectArgs(
      {
        version: {
          type: "string",
          description: "Versión/tag a publicar, por ejemplo 1.0.5.",
        },
      },
      ["project", "version"],
    ),
    handler: async ({ project, version }) => {
      const resolved = await resolveProject(project);
      return tauri("publish_release", {
        projectId: resolved.id,
        version,
      });
    },
  },
  {
    name: "github_releases",
    description: "Lista las releases de GitHub del proyecto.",
    inputSchema: projectArgs(),
    handler: async ({ project }) => {
      const resolved = await resolveProject(project);
      return tauri("github_releases", { projectId: resolved.id });
    },
  },
  {
    name: "github_rate_limit",
    description:
      "Último estado de rate limit de GitHub capturado por la app (no hace peticiones).",
    inputSchema: noArgs(),
    handler: async () => tauri("github_rate_limit"),
  },
  {
    name: "git_status",
    description: "Estado del working tree (archivos cambiados/staged).",
    inputSchema: projectArgs(),
    handler: async ({ project }) => {
      const resolved = await resolveProject(project);
      return tauri("git_status", { projectId: resolved.id });
    },
  },
  {
    name: "git_log",
    description: "Últimos commits del proyecto.",
    inputSchema: projectArgs({
      limit: {
        type: "integer",
        minimum: 1,
        maximum: 200,
        description: "Número de commits (por defecto 20).",
      },
      offset: {
        type: "integer",
        minimum: 0,
        description: "Desplazamiento (por defecto 0).",
      },
    }),
    handler: async ({ project, limit, offset }) => {
      const resolved = await resolveProject(project);
      return tauri("git_log", {
        projectId: resolved.id,
        limit: limit ?? 20,
        offset: offset ?? 0,
      });
    },
  },
  {
    name: "import_signing",
    description:
      "Importa una clave privada de Tauri (.key) al keychain para este proyecto.",
    inputSchema: projectArgs(
      {
        path: {
          type: "string",
          description: "Ruta absoluta al archivo .key.",
        },
        password: {
          type: "string",
          description: "Contraseña de la clave, si tiene. Opcional.",
        },
      },
      ["project", "path"],
    ),
    handler: async ({ project, path, password }) => {
      const resolved = await resolveProject(project);
      return tauri("publish_import_signing", {
        projectId: resolved.id,
        path,
        password: password ?? null,
      });
    },
  },
  {
    name: "clear_signing",
    description: "Elimina la clave de firma guardada para el proyecto.",
    inputSchema: projectArgs(),
    handler: async ({ project }) => {
      const resolved = await resolveProject(project);
      return tauri("publish_clear_signing", { projectId: resolved.id });
    },
  },
  {
    name: "generate_signing",
    description:
      "Genera una clave de firma nueva y actualiza la pubkey del proyecto. Cambia la cadena de actualizaciones: las instalaciones antiguas necesitan una instalación manual.",
    inputSchema: projectArgs(),
    handler: async ({ project }) => {
      const resolved = await resolveProject(project);
      return tauri("publish_generate_signing", { projectId: resolved.id });
    },
  },
];

const toolMap = new Map(TOOLS.map((tool) => [tool.name, tool]));

function textResult(value) {
  const text =
    typeof value === "string" ? value : JSON.stringify(value, null, 2);
  return { content: [{ type: "text", text: text ?? "null" }] };
}

function errorResult(error) {
  const message = error instanceof Error ? error.message : String(error);
  return { content: [{ type: "text", text: message }], isError: true };
}

function rpcResult(id, result) {
  return { jsonrpc: "2.0", id, result };
}

async function handle(message) {
  const { id, method, params } = message;

  if (method === "initialize") {
    return rpcResult(id, {
      protocolVersion: params?.protocolVersion ?? "2024-11-05",
      capabilities: { tools: {} },
      serverInfo: SERVER,
      instructions: INSTRUCTIONS,
    });
  }

  if (method?.startsWith("notifications/")) return null;

  if (method === "ping") return rpcResult(id, {});

  if (method === "tools/list") {
    return rpcResult(id, {
      tools: TOOLS.map((tool) => ({
        name: tool.name,
        description: tool.description,
        inputSchema: tool.inputSchema,
      })),
    });
  }

  if (method === "tools/call") {
    const name = params?.name;
    const args = params?.arguments ?? {};
    const tool = toolMap.get(name);
    if (!tool) {
      return rpcResult(id, errorResult(new Error(`Herramienta desconocida: ${name}`)));
    }
    try {
      return rpcResult(id, textResult(await tool.handler(args)));
    } catch (error) {
      return rpcResult(id, errorResult(error));
    }
  }

  return {
    jsonrpc: "2.0",
    id,
    error: { code: -32601, message: `Método no soportado: ${method}` },
  };
}

const rl = readline.createInterface({
  input: process.stdin,
  crlfDelay: Infinity,
});

let queue = Promise.resolve();

rl.on("line", (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;
  queue = queue
    .then(async () => {
      let message;
      try {
        message = JSON.parse(trimmed);
      } catch {
        process.stdout.write(
          `${JSON.stringify({
            jsonrpc: "2.0",
            id: null,
            error: { code: -32700, message: "JSON inválido" },
          })}\n`,
        );
        return;
      }
      const response = await handle(message);
      if (response) process.stdout.write(`${JSON.stringify(response)}\n`);
    })
    .catch((error) => {
      console.error("[mlagit-mcp]", error);
    });
});

rl.on("close", () => {
  queue.finally(() => process.exit(0));
});

console.error("[mlagit-mcp] listo; esperando mensajes MCP");
