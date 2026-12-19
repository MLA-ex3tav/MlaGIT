import { useMutation, useQueryClient } from "@tanstack/react-query";
import { XIcon } from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { api, toAppError } from "@/lib/api";
import type { ProviderId } from "@/lib/bindings";
import { providerLabels } from "@/lib/format";
import { strings } from "@/lib/strings";

import { providerKeys } from "./hooks";

export function CancelDeploymentButton({ projectId, provider, deploymentId }: {
  projectId: string;
  provider: ProviderId;
  deploymentId: string;
}) {
  const client = useQueryClient();
  const cancel = useMutation({
    mutationFn: () => api.cancelDeployment(projectId, provider, deploymentId),
    onSuccess: () => toast.success(strings.publish.deployCanceled),
    onError: (error) => toast.error(toAppError(error).message),
    onSettled: () => {
      void client.invalidateQueries({ queryKey: providerKeys.deploys(projectId) });
      void client.invalidateQueries({ queryKey: providerKeys.history(projectId) });
    },
  });
  const label = cancel.isPending
    ? strings.publish.canceling
    : `${strings.publish.cancelDeploy} · ${providerLabels[provider]}`;

  return (
    <Button
      size="icon-xs"
      variant="ghost"
      className="text-muted-foreground hover:text-destructive"
      aria-label={label}
      title={label}
      disabled={cancel.isPending || cancel.isSuccess}
      onClick={() => cancel.mutate()}
    >
      <XIcon aria-hidden="true" />
    </Button>
  );
}
