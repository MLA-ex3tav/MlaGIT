import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { ErrorState, LoadingState } from "@/components/state";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { api, toAppError } from "@/lib/api";

const statusKey = ["vault", "passphraseStatus"];

export function VaultSettings() {
  const client = useQueryClient();
  const status = useQuery({ queryKey: statusKey, queryFn: api.vaultPassphraseStatus });
  const [pending, setPending] = useState(false);
  const [revision, setRevision] = useState(0);
  const [error, setError] = useState("");

  if (status.isError) return <ErrorState error={status.error} onRetry={() => void status.refetch()} />;
  if (status.isPending) return <LoadingState />;

  async function save(form: HTMLFormElement) {
    if (pending) return;
    const fields = new FormData(form);
    const next = String(fields.get("next"));
    if (next.trim().length < 4) return setError("Usa al menos 4 caracteres.");
    if (next !== fields.get("confirm")) return setError("Las claves no coinciden.");
    setPending(true);
    setError("");
    try {
      await api.vaultSetPassphrase(status.data ? String(fields.get("current")) : null, next);
      setRevision((value) => value + 1);
      client.setQueryData(statusKey, true);
      toast.success("Clave de bóveda guardada");
    } catch (cause) {
      setError(toAppError(cause).message);
    } finally {
      setPending(false);
    }
  }

  return (
    <form className="max-w-xl space-y-4 rounded-xl bg-card p-5"
      onSubmit={(event) => { event.preventDefault(); void save(event.currentTarget); }}>
      <div className="space-y-1">
        <h3>{status.data ? "Cambiar clave" : "Crear clave"}</h3>
        <p className="text-sm text-muted-foreground">
          Esta clave permite ver y exportar archivos sin cifrar en todos tus proyectos.
        </p>
      </div>
      <fieldset key={revision} disabled={pending} className="space-y-4">
        {status.data && (
          <div className="space-y-2">
            <Label htmlFor="vault-current">Clave actual</Label>
            <Input id="vault-current" name="current" type="password" autoComplete="current-password" required />
          </div>
        )}
        <div className="space-y-2">
          <Label htmlFor="vault-next">Nueva clave</Label>
          <Input id="vault-next" name="next" type="password" autoComplete="new-password" required />
        </div>
        <div className="space-y-2">
          <Label htmlFor="vault-confirm">Confirmar nueva clave</Label>
          <Input id="vault-confirm" name="confirm" type="password" autoComplete="new-password" required />
        </div>
        {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
        <Button type="submit" disabled={pending}>{pending ? "Guardando…" : "Guardar clave"}</Button>
      </fieldset>
    </form>
  );
}
