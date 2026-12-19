import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  CopyIcon,
  DownloadIcon,
  EyeIcon,
  FilePlus2Icon,
  FolderOutputIcon,
  KeyRoundIcon,
  Loader2Icon,
  LockIcon,
  RefreshCwIcon,
  RotateCcwIcon,
  Trash2Icon,
  UploadIcon,
} from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Disclosure } from "@/components/ui/disclosure";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, toAppError } from "@/lib/api";
import type { Project, VaultEntry, VaultRevealedEntry } from "@/lib/bindings";
import { strings } from "@/lib/strings";
import { cn } from "@/lib/utils";

function categoryLabel(category: string): string {
  switch (category) {
    case "env":
      return strings.vault.categoryEnv;
    case "signing":
      return strings.vault.categorySigning;
    case "config":
      return strings.vault.categoryConfig;
    default:
      return strings.vault.categoryCustom;
  }
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

type PendingPlainAction =
  | { kind: "reveal"; entry: VaultEntry }
  | { kind: "exportPlainFolder" }
  | null;

export function VaultPanel({ project }: { project: Project }) {
  const queryClient = useQueryClient();
  const queryKey = ["vault", project.id];

  // Al abrir el proyecto sincroniza automáticamente los archivos sensibles.
  const { data: entries = [], isFetching } = useQuery<VaultEntry[]>({
    queryKey,
    queryFn: async () => {
      const result = await api.vaultSync(project.id);
      return result.entries;
    },
    staleTime: 30_000,
  });

  const { data: hasPassphrase = false } = useQuery<boolean>({
    queryKey: ["vault", "passphraseStatus"],
    queryFn: api.vaultPassphraseStatus,
    staleTime: 60_000,
  });

  const [busy, setBusy] = useState(false);
  const [transferMode, setTransferMode] = useState<"export" | "import" | null>(
    null,
  );
  const [password, setPassword] = useState("");
  const [restoreOnImport, setRestoreOnImport] = useState(true);
  const [transferError, setTransferError] = useState<string | null>(null);

  // Clave maestra de desbloqueo en memoria para la sesión actual.
  const [sessionKey, setSessionKey] = useState<string | null>(null);
  const [keyDialogMode, setKeyDialogMode] = useState<
    "unlock" | "create" | "change" | null
  >(null);
  const [pendingAction, setPendingAction] = useState<PendingPlainAction>(null);
  const [currentKeyInput, setCurrentKeyInput] = useState("");
  const [keyInput, setKeyInput] = useState("");
  const [confirmKeyInput, setConfirmKeyInput] = useState("");
  const [keyError, setKeyError] = useState<string | null>(null);
  const [revealed, setRevealed] = useState<VaultRevealedEntry | null>(null);

  const missingCount = entries.filter(
    (entry) => entry.status === "missing_local",
  ).length;
  const summary =
    entries.length === 0
      ? "0"
      : missingCount > 0
        ? `${entries.length} · ${missingCount} ${missingCount === 1 ? "falta" : "faltan"}`
        : `${entries.length}`;

  async function handleSync() {
    setBusy(true);
    try {
      const result = await api.vaultSync(project.id);
      queryClient.setQueryData<VaultEntry[]>(queryKey, result.entries);
      toast.success(
        strings.vault.syncedToast.replace(
          "{count}",
          String(result.entries.length),
        ),
      );
    } catch (cause) {
      toast.error(toAppError(cause).message);
    } finally {
      setBusy(false);
    }
  }

  async function handleAddFile() {
    try {
      const picked = await openDialog({
        title: strings.vault.addFile,
        defaultPath: project.path,
        multiple: false,
      });
      if (!picked || Array.isArray(picked)) return;
      setBusy(true);
      await api.vaultAddFile(project.id, picked);
      const updated = await api.vaultList(project.id);
      queryClient.setQueryData<VaultEntry[]>(queryKey, updated);
      toast.success(strings.vault.addedToast);
    } catch (cause) {
      toast.error(toAppError(cause).message);
    } finally {
      setBusy(false);
    }
  }

  async function handleRestore(entryId: string | null) {
    setBusy(true);
    try {
      const result = await api.vaultRestore(project.id, entryId);
      const updated = await api.vaultList(project.id);
      queryClient.setQueryData<VaultEntry[]>(queryKey, updated);
      if (result.restored.length > 0) {
        toast.success(
          strings.vault.restoredToast.replace(
            "{count}",
            String(result.restored.length),
          ),
        );
      }
    } catch (cause) {
      toast.error(toAppError(cause).message);
    } finally {
      setBusy(false);
    }
  }

  async function handleRemove(entryId: string) {
    setBusy(true);
    try {
      await api.vaultRemoveEntry(project.id, entryId);
      queryClient.setQueryData<VaultEntry[]>(queryKey, (current) =>
        (current ?? []).filter((item) => item.id !== entryId),
      );
      toast.success(strings.vault.removedToast);
    } catch (cause) {
      toast.error(toAppError(cause).message);
    } finally {
      setBusy(false);
    }
  }

  async function runPlainAction(
    action: Exclude<PendingPlainAction, null>,
    passphrase: string,
  ): Promise<boolean> {
    if (action.kind === "reveal") {
      setBusy(true);
      try {
        const data = await api.vaultRevealEntry(
          project.id,
          action.entry.id,
          passphrase,
        );
        setSessionKey(passphrase);
        setRevealed(data);
        return true;
      } catch (cause) {
        const err = toAppError(cause);
        if (err.code === "AUTH_INVALID") {
          setSessionKey(null);
        }
        setKeyError(err.message);
        return false;
      } finally {
        setBusy(false);
      }
    }

    // Exportar carpeta sin cifrar
    const destDir = await openDialog({
      title: strings.vault.exportPlainFolder,
      directory: true,
      multiple: false,
    });
    if (!destDir || Array.isArray(destDir)) return true;

    setBusy(true);
    try {
      const result = await api.vaultExportPlainFolder(
        project.id,
        destDir,
        passphrase,
      );
      setSessionKey(passphrase);
      toast.success(
        strings.vault.plainFolderToast.replace(
          "{count}",
          String(result.restored.length),
        ),
      );
      return true;
    } catch (cause) {
      const err = toAppError(cause);
      if (err.code === "AUTH_INVALID") {
        setSessionKey(null);
      }
      setKeyError(err.message);
      return false;
    } finally {
      setBusy(false);
    }
  }

  function requestPlainAction(action: Exclude<PendingPlainAction, null>) {
    setKeyError(null);
    if (sessionKey) {
      void runPlainAction(action, sessionKey).then((ok) => {
        if (!ok) {
          setPendingAction(action);
          setKeyDialogMode("unlock");
        }
      });
      return;
    }
    setPendingAction(action);
    setKeyInput("");
    setConfirmKeyInput("");
    setCurrentKeyInput("");
    setKeyDialogMode(hasPassphrase ? "unlock" : "create");
  }

  function closeKeyDialog() {
    setKeyDialogMode(null);
    setPendingAction(null);
    setCurrentKeyInput("");
    setKeyInput("");
    setConfirmKeyInput("");
    setKeyError(null);
  }

  async function handleKeySubmit() {
    setKeyError(null);
    if (keyDialogMode === "create" || keyDialogMode === "change") {
      if (keyInput.trim().length < 4) {
        setKeyError("La clave debe tener al menos 4 caracteres.");
        return;
      }
      if (keyInput !== confirmKeyInput) {
        setKeyError(strings.vault.keyMismatch);
        return;
      }
      setBusy(true);
      try {
        await api.vaultSetPassphrase(
          keyDialogMode === "change" ? currentKeyInput : null,
          keyInput,
        );
        queryClient.setQueryData<boolean>(["vault", "passphraseStatus"], true);
        setSessionKey(keyInput);
        toast.success(strings.vault.keySavedToast);
        const action = pendingAction;
        closeKeyDialog();
        if (action) {
          await runPlainAction(action, keyInput);
        }
      } catch (cause) {
        setKeyError(toAppError(cause).message);
      } finally {
        setBusy(false);
      }
      return;
    }

    if (keyDialogMode === "unlock") {
      if (!keyInput.trim()) {
        setKeyError("Introduce tu clave de bóveda.");
        return;
      }
      const action = pendingAction;
      if (!action) {
        closeKeyDialog();
        return;
      }
      const ok = await runPlainAction(action, keyInput);
      if (ok) {
        closeKeyDialog();
      }
    }
  }

  async function handleSavePlainEntry() {
    if (!revealed || !sessionKey) return;
    const baseName = revealed.relPath.split("/").pop() ?? revealed.relPath;
    try {
      const dest = await saveDialog({
        title: strings.vault.savePlainFile,
        defaultPath: baseName,
      });
      if (!dest) return;
      setBusy(true);
      await api.vaultSavePlainEntry(project.id, revealed.id, dest, sessionKey);
      toast.success(strings.vault.plainSavedToast);
    } catch (cause) {
      toast.error(toAppError(cause).message);
    } finally {
      setBusy(false);
    }
  }

  async function handleCopyPlain() {
    if (!revealed?.textContent) return;
    try {
      await navigator.clipboard.writeText(revealed.textContent);
      toast.success(strings.vault.copiedPlain);
    } catch {
      toast.error("No se pudo copiar al portapapeles.");
    }
  }

  async function handleTransferSubmit() {
    if (password.trim().length < 6) {
      setTransferError("Usa una contraseña de al menos 6 caracteres.");
      return;
    }
    setTransferError(null);

    if (transferMode === "export") {
      try {
        const dest = await saveDialog({
          title: strings.vault.exportTitle,
          defaultPath: `${project.name}.mlavault`,
          filters: [{ name: "MlaGIT Vault", extensions: ["mlavault"] }],
        });
        if (!dest) return;
        setBusy(true);
        const result = await api.vaultExport(project.id, dest, password);
        toast.success(
          strings.vault.exportedToast.replace(
            "{count}",
            String(result.filesCount),
          ),
        );
        closeTransferDialog();
      } catch (cause) {
        setTransferError(toAppError(cause).message);
      } finally {
        setBusy(false);
      }
    } else if (transferMode === "import") {
      try {
        const source = await openDialog({
          title: strings.vault.importTitle,
          multiple: false,
          filters: [{ name: "MlaGIT Vault", extensions: ["mlavault"] }],
        });
        if (!source || Array.isArray(source)) return;
        setBusy(true);
        const result = await api.vaultImport(
          project.id,
          source,
          password,
          restoreOnImport,
        );
        queryClient.setQueryData<VaultEntry[]>(queryKey, result.entries);
        toast.success(
          strings.vault.importedToast.replace(
            "{count}",
            String(result.added + result.updated + result.unchanged),
          ),
        );
        closeTransferDialog();
      } catch (cause) {
        setTransferError(toAppError(cause).message);
      } finally {
        setBusy(false);
      }
    }
  }

  function closeTransferDialog() {
    setTransferMode(null);
    setPassword("");
    setTransferError(null);
  }

  return (
    <>
      <Disclosure
        className="bg-card"
        title={strings.vault.title}
        summary={summary}
      >
        <div className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="text-[11.5px] text-muted-foreground">
              {strings.vault.autoHint}
            </p>
            <div className="flex flex-wrap items-center gap-1.5">
              <Button
                size="xs"
                variant="outline"
                disabled={busy || isFetching}
                onClick={() => void handleSync()}
              >
                {isFetching || busy ? (
                  <Loader2Icon
                    aria-hidden="true"
                    className="size-3 animate-spin"
                  />
                ) : (
                  <RefreshCwIcon aria-hidden="true" className="size-3" />
                )}
                {strings.vault.sync}
              </Button>
              <Button
                size="xs"
                variant="outline"
                disabled={busy}
                onClick={() => void handleAddFile()}
              >
                <FilePlus2Icon aria-hidden="true" className="size-3" />
                {strings.vault.addFile}
              </Button>
              {entries.length > 0 ? (
                <Button
                  size="xs"
                  variant="outline"
                  disabled={busy}
                  onClick={() => void handleRestore(null)}
                >
                  <RotateCcwIcon aria-hidden="true" className="size-3" />
                  {strings.vault.restoreAll}
                </Button>
              ) : null}
            </div>
          </div>

          {entries.length === 0 ? (
            <p className="text-[12.5px] text-muted-foreground">
              {strings.vault.empty}
            </p>
          ) : (
            <ul className="divide-y divide-border/40">
              {entries.map((entry) => (
                <li
                  key={entry.id}
                  className="flex items-center justify-between gap-3 py-2 text-[12.5px]"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span
                        className="truncate font-mono text-[12px]"
                        title={entry.relPath}
                      >
                        {entry.relPath}
                      </span>
                      <span className="shrink-0 rounded bg-muted/60 px-1.5 py-0.5 text-[10px] text-muted-foreground">
                        {categoryLabel(entry.category)}
                      </span>
                    </div>
                    <div className="mt-0.5 flex items-center gap-2 text-[11px] text-muted-foreground">
                      <span
                        className={cn(
                          entry.status === "missing_local" && "text-warning",
                          entry.status === "synced" && "text-success",
                        )}
                      >
                        {entry.status === "missing_local"
                          ? strings.vault.statusMissing
                          : entry.status === "modified"
                            ? strings.vault.statusModified
                            : strings.vault.statusSynced}
                      </span>
                      <span>·</span>
                      <span className="font-mono tabular-nums">
                        {formatSize(entry.sizeBytes)}
                      </span>
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-1">
                    <Button
                      size="xs"
                      variant="ghost"
                      disabled={busy}
                      onClick={() =>
                        requestPlainAction({ kind: "reveal", entry })
                      }
                      title={strings.vault.revealAction}
                    >
                      <EyeIcon aria-hidden="true" className="size-3" />
                      {strings.vault.revealAction}
                    </Button>
                    <Button
                      size="xs"
                      variant={
                        entry.status === "missing_local" ? "default" : "ghost"
                      }
                      disabled={busy}
                      onClick={() => void handleRestore(entry.id)}
                      title={strings.vault.restoreOne}
                    >
                      <RotateCcwIcon aria-hidden="true" className="size-3" />
                      {strings.vault.restoreOne}
                    </Button>
                    <Button
                      size="icon-xs"
                      variant="ghost"
                      className="text-muted-foreground hover:text-destructive"
                      disabled={busy}
                      onClick={() => void handleRemove(entry.id)}
                      aria-label={strings.vault.remove}
                      title={strings.vault.remove}
                    >
                      <Trash2Icon aria-hidden="true" className="size-3.5" />
                    </Button>
                  </div>
                </li>
              ))}
            </ul>
          )}

          <div className="flex flex-wrap items-center gap-2 pt-1">
            {entries.length > 0 ? (
              <>
                <Button
                  size="xs"
                  variant="ghost"
                  disabled={busy}
                  onClick={() =>
                    requestPlainAction({ kind: "exportPlainFolder" })
                  }
                >
                  <FolderOutputIcon aria-hidden="true" className="size-3" />
                  {strings.vault.exportPlainFolder}
                </Button>
                <Button
                  size="xs"
                  variant="ghost"
                  disabled={busy}
                  onClick={() => {
                    setTransferError(null);
                    setTransferMode("export");
                  }}
                >
                  <DownloadIcon aria-hidden="true" className="size-3" />
                  {strings.vault.exportBackup}
                </Button>
              </>
            ) : null}
            <Button
              size="xs"
              variant="ghost"
              disabled={busy}
              onClick={() => {
                setTransferError(null);
                setTransferMode("import");
              }}
            >
              <UploadIcon aria-hidden="true" className="size-3" />
              {strings.vault.importBackup}
            </Button>
            {hasPassphrase ? (
              <Button
                size="xs"
                variant="ghost"
                disabled={busy}
                onClick={() => {
                  setKeyError(null);
                  setPendingAction(null);
                  setCurrentKeyInput("");
                  setKeyInput("");
                  setConfirmKeyInput("");
                  setKeyDialogMode("change");
                }}
              >
                <KeyRoundIcon aria-hidden="true" className="size-3" />
                {strings.vault.changeKey}
              </Button>
            ) : null}
            {sessionKey ? (
              <Button
                size="xs"
                variant="ghost"
                className="text-muted-foreground"
                onClick={() => {
                  setSessionKey(null);
                  setRevealed(null);
                }}
              >
                <LockIcon aria-hidden="true" className="size-3" />
                {strings.vault.lockSession}
              </Button>
            ) : null}
          </div>
        </div>
      </Disclosure>

      {/* Diálogo de clave maestra de la bóveda */}
      <Dialog
        open={keyDialogMode !== null}
        onOpenChange={(open) => {
          if (!open) closeKeyDialog();
        }}
      >
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>
              {keyDialogMode === "create"
                ? strings.vault.createKeyTitle
                : keyDialogMode === "change"
                  ? strings.vault.changeKey
                  : strings.vault.unlockTitle}
            </DialogTitle>
            <DialogDescription>
              {keyDialogMode === "create"
                ? strings.vault.createKeyDescription
                : strings.vault.unlockDescription}
            </DialogDescription>
          </DialogHeader>

          <div className="space-y-3">
            {keyDialogMode === "change" ? (
              <div className="space-y-1.5">
                <Label htmlFor="vault-current-key" className="text-[11.5px]">
                  {strings.vault.currentKeyLabel}
                </Label>
                <Input
                  id="vault-current-key"
                  type="password"
                  autoComplete="off"
                  value={currentKeyInput}
                  onChange={(event) => setCurrentKeyInput(event.target.value)}
                />
              </div>
            ) : null}

            <div className="space-y-1.5">
              <Label htmlFor="vault-master-key" className="text-[11.5px]">
                {keyDialogMode === "unlock"
                  ? "Clave de la bóveda"
                  : strings.vault.newKeyLabel}
              </Label>
              <Input
                id="vault-master-key"
                type="password"
                autoComplete="off"
                value={keyInput}
                placeholder={strings.vault.keyPlaceholder}
                onChange={(event) => setKeyInput(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && keyDialogMode === "unlock") {
                    event.preventDefault();
                    void handleKeySubmit();
                  }
                }}
              />
            </div>

            {keyDialogMode === "create" || keyDialogMode === "change" ? (
              <div className="space-y-1.5">
                <Label htmlFor="vault-confirm-key" className="text-[11.5px]">
                  {strings.vault.confirmKeyLabel}
                </Label>
                <Input
                  id="vault-confirm-key"
                  type="password"
                  autoComplete="off"
                  value={confirmKeyInput}
                  onChange={(event) => setConfirmKeyInput(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      event.preventDefault();
                      void handleKeySubmit();
                    }
                  }}
                />
              </div>
            ) : null}

            {keyError ? (
              <p role="alert" className="text-[12.5px] text-destructive">
                {keyError}
              </p>
            ) : null}
          </div>

          <DialogFooter>
            <Button variant="ghost" onClick={closeKeyDialog}>
              {strings.common.cancel}
            </Button>
            <Button disabled={busy} onClick={() => void handleKeySubmit()}>
              {busy
                ? strings.common.working
                : keyDialogMode === "unlock"
                  ? strings.vault.unlockAction
                  : strings.vault.createKeyAction}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {/* Visor de contenido descifrado */}
      <Dialog
        open={revealed !== null}
        onOpenChange={(open) => {
          if (!open) setRevealed(null);
        }}
      >
        <DialogContent className="sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle className="font-mono text-sm">
              {revealed?.relPath}
            </DialogTitle>
            <DialogDescription>
              {revealed ? formatSize(revealed.sizeBytes) : ""}
            </DialogDescription>
          </DialogHeader>

          {revealed?.isText ? (
            <pre className="max-h-96 overflow-auto rounded-lg bg-muted/50 p-3 font-mono text-[12px] leading-relaxed select-text whitespace-pre-wrap break-all">
              {revealed.textContent}
            </pre>
          ) : (
            <p className="text-[13px] text-muted-foreground">
              {strings.vault.binaryNotice}
            </p>
          )}

          <DialogFooter>
            {revealed?.isText ? (
              <Button variant="outline" onClick={() => void handleCopyPlain()}>
                <CopyIcon aria-hidden="true" className="size-3.5" />
                {strings.vault.copyPlain}
              </Button>
            ) : null}
            <Button
              disabled={busy}
              onClick={() => void handleSavePlainEntry()}
            >
              <DownloadIcon aria-hidden="true" className="size-3.5" />
              {strings.vault.savePlainFile}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {/* Diálogo de exportar/importar .mlavault */}
      <Dialog
        open={transferMode !== null}
        onOpenChange={(open) => {
          if (!open) closeTransferDialog();
        }}
      >
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>
              {transferMode === "export"
                ? strings.vault.exportTitle
                : strings.vault.importTitle}
            </DialogTitle>
            <DialogDescription>
              {transferMode === "export"
                ? strings.vault.exportDescription
                : strings.vault.importDescription}
            </DialogDescription>
          </DialogHeader>

          <div className="space-y-3">
            <div className="space-y-1.5">
              <Label htmlFor="vault-password" className="text-[11.5px]">
                {strings.vault.passwordLabel}
              </Label>
              <Input
                id="vault-password"
                type="password"
                autoComplete="off"
                value={password}
                placeholder={strings.vault.passwordPlaceholder}
                onChange={(event) => setPassword(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") {
                    event.preventDefault();
                    void handleTransferSubmit();
                  }
                }}
              />
            </div>

            {transferMode === "import" ? (
              <label className="flex cursor-pointer items-center gap-2 text-[12.5px] text-muted-foreground">
                <input
                  type="checkbox"
                  checked={restoreOnImport}
                  onChange={(event) => setRestoreOnImport(event.target.checked)}
                  className="size-3.5 accent-primary"
                />
                {strings.vault.restoreOnImport}
              </label>
            ) : null}

            {transferError ? (
              <p role="alert" className="text-[12.5px] text-destructive">
                {transferError}
              </p>
            ) : null}
          </div>

          <DialogFooter>
            <Button variant="ghost" onClick={closeTransferDialog}>
              {strings.common.cancel}
            </Button>
            <Button
              disabled={busy}
              onClick={() => void handleTransferSubmit()}
            >
              {busy
                ? strings.common.working
                : transferMode === "export"
                  ? strings.vault.exportAction
                  : strings.vault.importAction}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
