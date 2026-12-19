import { commands } from "@/lib/bindings";
import type {
  BranchInfo,
  BuildInfo,
  BuildResult,
  CommitResult,
  CommitSummary,
  ConflictFile,
  CreatePullRequest_Deserialize,
  CreateRelease_Deserialize,
  DeployCard,
  DetectedCredential,
  DetectedGithubToken,
  CleanupReport,
  CleanupResult,
  Detection,
  DependencyReport,
  DeviceCode,
  DevicePoll,
  DevStatus,
  EnvSessionStatus,
  FileDiff,
  GeneratedSigning,
  GithubConnection,
  LastVersion,
  MergeResult,
  OperationKind,
  Project,
  ProjectAdded,
  ProjectLogo,
  ProviderHealth,
  ProviderId,
  ProviderInfo,
  ProviderDeployResult,
  PublishedRelease,
  PullRequestDetail,
  PullRequestSummary,
  RateLimit,
  ReleaseInfo,
  ReleasePreview,
  UpdateSimulation,
  VaultEntry,
  VaultExportResult,
  VaultRestoreResult,
  VaultRevealedEntry,
  VaultSyncResult,
  WebCheckpoint,
  WebPreview,
  WirelessQrPairing,
  WirelessQrPoll,
  WirelessStatus,
  WorkflowRun,
  WorktreeStatus,
} from "@/lib/bindings";

export type AppErrorShape = {
  code: string;
  message: string;
  retryable: boolean;
  details?: string | null;
};

export function toAppError(error: unknown): AppErrorShape {
  if (typeof error === "object" && error !== null) {
    const candidate = error as Partial<AppErrorShape>;
    if (
      typeof candidate.code === "string" &&
      typeof candidate.message === "string"
    ) {
      return {
        code: candidate.code,
        message: candidate.message,
        retryable: Boolean(candidate.retryable),
        details: candidate.details ?? null,
      };
    }
  }
  if (error instanceof Error) {
    return { code: "INTERNAL", message: error.message, retryable: false };
  }
  return {
    code: "INTERNAL",
    message: "Ocurrió un error inesperado.",
    retryable: false,
  };
}

export const api = {
  appVersion: (): Promise<string> => commands.appVersion(),
  projectDependencies: (projectId: string): Promise<DependencyReport> =>
    commands.envDependencies(projectId, true),
  updateProjectDependency: (projectId: string, name: string, version: string, changeRange: boolean): Promise<DependencyReport> =>
    commands.envUpdateDependency(projectId, name, version, changeRange),
  updateAllProjectDependencies: (projectId: string): Promise<DependencyReport> =>
    commands.envUpdateDependencies(projectId),
  envCleanupScan: (projectId: string): Promise<CleanupReport> =>
    commands.envCleanupScan(projectId),
  envCleanupRun: (projectId: string, itemIds: string[]): Promise<CleanupResult> =>
    commands.envCleanupRun(projectId, itemIds),
  cancelOperation: (projectId: string, kind: OperationKind): Promise<boolean> =>
    commands.cancelOperation(projectId, kind),
  cancelDeployment: (projectId: string, providerId: ProviderId, deploymentId: string): Promise<null> =>
    commands.providersCancelDeployment(projectId, providerId, deploymentId),
  listProjects: (): Promise<Project[]> => commands.projectsList(),
  projectLogos: (): Promise<ProjectLogo[]> => commands.projectsLogos(),
  setProjectIcon: (projectId: string, path: string | null): Promise<Project> =>
    commands.projectsSetIcon(projectId, path),
  relocateMissingProjects: (projectIds: string[]): Promise<Project[]> =>
    commands.projectsRelocateMissing(projectIds),
  addLocal: (path: string, init: boolean): Promise<ProjectAdded> =>
    commands.projectsAddLocal(path, init),
  clone: (repoFullName: string, dest: string): Promise<ProjectAdded> =>
    commands.projectsClone(repoFullName, dest),
  detections: (projectId: string): Promise<Detection[]> =>
    commands.projectsDetections(projectId),
  removeProject: (projectId: string): Promise<null> =>
    commands.projectsRemove(projectId),
  touchProject: (projectId: string): Promise<null> =>
    commands.projectsTouch(projectId),
  webCheckpoints: (projectId: string): Promise<WebCheckpoint[]> =>
    commands.webCheckpointsList(projectId),
  saveWebCheckpoint: (projectId: string): Promise<WebCheckpoint> =>
    commands.webCheckpointSave(projectId),
  restoreWebCheckpoint: (projectId: string, checkpointId: string): Promise<null> =>
    commands.webCheckpointRestore(projectId, checkpointId),
  vaultList: (projectId: string): Promise<VaultEntry[]> =>
    commands.vaultList(projectId),
  vaultSync: (projectId: string): Promise<VaultSyncResult> =>
    commands.vaultSync(projectId),
  vaultAddFile: (projectId: string, filePath: string): Promise<VaultEntry> =>
    commands.vaultAddFile(projectId, filePath),
  vaultRestore: (projectId: string, entryId: string | null): Promise<VaultRestoreResult> =>
    commands.vaultRestore(projectId, entryId),
  vaultRemoveEntry: (projectId: string, entryId: string): Promise<null> =>
    commands.vaultRemoveEntry(projectId, entryId),
  vaultExport: (projectId: string, destPath: string, password: string): Promise<VaultExportResult> =>
    commands.vaultExport(projectId, destPath, password),
  vaultImport: (
    projectId: string,
    sourcePath: string,
    password: string,
    restoreToProject: boolean,
  ): Promise<VaultSyncResult> =>
    commands.vaultImport(projectId, sourcePath, password, restoreToProject),
  vaultPassphraseStatus: (): Promise<boolean> =>
    commands.vaultPassphraseStatus(),
  vaultSetPassphrase: (
    currentPassphrase: string | null,
    newPassphrase: string,
  ): Promise<null> =>
    commands.vaultSetPassphrase(currentPassphrase, newPassphrase),
  vaultRevealEntry: (
    projectId: string,
    entryId: string,
    passphrase: string,
  ): Promise<VaultRevealedEntry> =>
    commands.vaultRevealEntry(projectId, entryId, passphrase),
  vaultSavePlainEntry: (
    projectId: string,
    entryId: string,
    destPath: string,
    passphrase: string,
  ): Promise<string> =>
    commands.vaultSavePlainEntry(projectId, entryId, destPath, passphrase),
  vaultExportPlainFolder: (
    projectId: string,
    destDir: string,
    passphrase: string,
  ): Promise<VaultRestoreResult> =>
    commands.vaultExportPlainFolder(projectId, destDir, passphrase),
  openProjectPath: (projectId: string, path: string): Promise<null> =>
    commands.openProjectPath(projectId, path),
  githubConnection: (): Promise<GithubConnection | null> =>
    commands.githubConnection(),
  connectGithub: (token: string): Promise<GithubConnection> =>
    commands.githubConnect(token),
  githubDeviceStart: (clientId: string): Promise<DeviceCode> =>
    commands.githubDeviceStart(clientId),
  githubDevicePoll: (
    clientId: string,
    deviceCode: string,
  ): Promise<DevicePoll> =>
    commands.githubDevicePoll(clientId, deviceCode),
  disconnectGithub: (): Promise<null> => commands.githubDisconnect(),
  githubCreateRepoForProject: (
    projectId: string,
    name: string,
    isPrivate: boolean,
  ): Promise<Project> =>
    commands.githubCreateRepoForProject(projectId, name, isPrivate),

  gitStatus: (projectId: string): Promise<WorktreeStatus> =>
    commands.gitStatus(projectId),
  gitDiff: (
    projectId: string,
    staged: boolean,
    path: string | null,
  ): Promise<FileDiff[]> => commands.gitDiff(projectId, staged, path),
  gitCommitDiff: (
    projectId: string,
    sha: string,
    path: string | null,
  ): Promise<FileDiff[]> => commands.gitCommitDiff(projectId, sha, path),
  gitStage: (projectId: string, paths: string[]): Promise<null> =>
    commands.gitStage(projectId, paths),
  gitUnstage: (projectId: string, paths: string[]): Promise<null> =>
    commands.gitUnstage(projectId, paths),
  gitStageHunks: (
    projectId: string,
    path: string,
    hunkIds: number[],
  ): Promise<null> => commands.gitStageHunks(projectId, path, hunkIds),
  gitCommit: (
    projectId: string,
    message: string,
    amend: boolean,
  ): Promise<CommitResult> => commands.gitCommit(projectId, message, amend),
  gitFetch: (projectId: string): Promise<null> =>
    commands.gitFetch(projectId),
  gitPull: (projectId: string): Promise<MergeResult> =>
    commands.gitPull(projectId),
  gitInit: (projectId: string): Promise<Project> => commands.gitInit(projectId),
  gitPush: (projectId: string): Promise<string> => commands.gitPush(projectId),
  gitLog: (projectId: string): Promise<CommitSummary[]> =>
    commands.gitLog(projectId, 50, 0),
  gitBranches: (projectId: string): Promise<BranchInfo[]> =>
    commands.gitBranches(projectId),
  gitCreateBranch: (
    projectId: string,
    name: string,
    checkout: boolean,
  ): Promise<null> => commands.gitCreateBranch(projectId, name, checkout),
  gitCheckout: (projectId: string, name: string): Promise<null> =>
    commands.gitCheckout(projectId, name),
  gitDeleteBranch: (projectId: string, name: string): Promise<null> =>
    commands.gitDeleteBranch(projectId, name),
  gitMerge: (projectId: string, name: string): Promise<MergeResult> =>
    commands.gitMerge(projectId, name),
  gitConflicts: (projectId: string): Promise<ConflictFile[]> =>
    commands.gitConflicts(projectId),
  gitResolveConflict: (
    projectId: string,
    path: string,
    strategy: "ours" | "theirs",
  ): Promise<null> => commands.gitResolveConflict(projectId, path, strategy),
  gitConflictContent: (projectId: string, path: string): Promise<string> =>
    commands.gitConflictContent(projectId, path),
  gitResolveConflictManual: (
    projectId: string,
    path: string,
    content: string,
  ): Promise<null> => commands.gitResolveConflictManual(projectId, path, content),

  githubPulls: (
    projectId: string,
    status: "open" | "closed" | "all",
  ): Promise<PullRequestSummary[]> =>
    commands.githubPulls(projectId, status),
  githubPullDetail: (
    projectId: string,
    number: number,
  ): Promise<PullRequestDetail> =>
    commands.githubPullDetail(projectId, number),
  githubCreatePull: (
    projectId: string,
    input: CreatePullRequest_Deserialize,
  ): Promise<PullRequestSummary> =>
    commands.githubCreatePull(projectId, input),
  githubActions: (projectId: string): Promise<WorkflowRun[]> =>
    commands.githubActions(projectId, 10),
  githubReleases: (projectId: string): Promise<ReleaseInfo[]> =>
    commands.githubReleases(projectId),
  githubCreateRelease: (
    projectId: string,
    input: CreateRelease_Deserialize,
  ): Promise<ReleaseInfo> =>
    commands.githubCreateRelease(projectId, input),
  githubRateLimit: (): Promise<RateLimit | null> =>
    commands.githubRateLimit(),

  providersList: (): Promise<ProviderInfo[]> => commands.providersList(),
  providersSetToken: (
    providerId: ProviderId,
    token: string,
  ): Promise<ProviderHealth> => commands.providersSetToken(providerId, token),
  providersTest: (providerId: ProviderId): Promise<ProviderHealth> =>
    commands.providersTest(providerId),
  providersClearToken: (providerId: ProviderId): Promise<null> =>
    commands.providersClearToken(providerId),
  providersDeploys: (projectId: string): Promise<DeployCard[]> =>
    commands.providersDeploys(projectId),
  providersDeployHistory: (projectId: string): Promise<DeployCard[]> =>
    commands.providersDeployHistory(projectId),
  providersDetect: (): Promise<DetectedCredential[]> =>
    commands.providersDetect(),
  providersImportDetected: (
    providerId: ProviderId,
  ): Promise<ProviderHealth> => commands.providersImportDetected(providerId),
  providersDeploy: (
    projectId: string,
    providerId: ProviderId,
  ): Promise<ProviderDeployResult> =>
    commands.providersDeploy(projectId, providerId),

  publishInfo: (projectId: string): Promise<BuildInfo> =>
    commands.publishInfo(projectId),
  publishDevStatus: (projectId: string): Promise<DevStatus> =>
    commands.publishDevStatus(projectId),
  publishDevRun: (
    projectId: string,
    kind?: string | null,
  ): Promise<DevStatus> => commands.publishDevRun(projectId, kind ?? null),
  publishDevStop: (projectId: string): Promise<boolean> =>
    commands.publishDevStop(projectId),
  publishWebPreview: (projectId: string): Promise<WebPreview> =>
    commands.publishWebPreview(projectId),
  previewTouchCursor: (label: string, enabled: boolean): Promise<null> =>
    commands.previewTouchCursor(label, enabled),
  previewClearCache: (label: string): Promise<null> =>
    commands.previewClearCache(label),
  previewRoundCorners: (label: string, radius: number, menu: [number, number, number, number] | null = null): Promise<null> =>
    commands.previewRoundCorners(label, radius, menu),
  previewDiagnostics: (label: string, clear = false): Promise<string[]> =>
    commands.previewDiagnostics(label, clear),
  previewCapture: (
    projectId: string,
    x: number,
    y: number,
    width: number,
    height: number,
  ) => commands.previewCapture(projectId, x, y, width, height),
  webPreflight: (projectId: string) => commands.webPreflight(projectId),
  projectEnvReport: (projectId: string) =>
    commands.projectEnvReport(projectId),
  terminalOpen: (projectId: string, cols: number, rows: number) =>
    commands.terminalOpen(projectId, cols, rows),
  terminalWrite: (projectId: string, data: string): Promise<null> =>
    commands.terminalWrite(projectId, data),
  terminalResize: (projectId: string, cols: number, rows: number): Promise<null> =>
    commands.terminalResize(projectId, cols, rows),
  terminalClose: (projectId: string): Promise<null> =>
    commands.terminalClose(projectId),
  projectEnvCompare: (projectId: string) => commands.projectEnvCompare(projectId),
  publishBuild: (
    projectId: string,
    version?: string,
    kind?: string | null,
  ): Promise<BuildResult> =>
    commands.publishBuild(projectId, version ?? null, kind ?? null),
  publishRelease: (
    projectId: string,
    version: string,
    kind?: string | null,
  ): Promise<PublishedRelease> =>
    commands.publishRelease(projectId, version, kind ?? null),
  publishReleasePreview: (
    projectId: string,
    version: string,
    kind?: string | null,
  ): Promise<ReleasePreview> =>
    commands.publishReleasePreview(projectId, version, kind ?? null),
  publishLastVersion: (projectId: string): Promise<LastVersion> =>
    commands.publishLastVersion(projectId),
  publishSimulateUpdate: (projectId: string): Promise<UpdateSimulation> =>
    commands.publishSimulateUpdate(projectId),
  publishSetSigning: (
    projectId: string,
    key: string,
    password?: string,
  ): Promise<null> =>
    commands.publishSetSigning(projectId, key, password ?? null),
  publishClearSigning: (projectId: string): Promise<null> =>
    commands.publishClearSigning(projectId),
  publishImportSigning: (
    projectId: string,
    path: string,
    password?: string,
  ): Promise<null> =>
    commands.publishImportSigning(projectId, path, password ?? null),
  publishGenerateSigning: (projectId: string): Promise<GeneratedSigning> =>
    commands.publishGenerateSigning(projectId),

  envStatus: (projectId: string): Promise<EnvSessionStatus> =>
    commands.envStatus(projectId),
  envRun: (projectId: string, action: string): Promise<EnvSessionStatus> =>
    commands.envRun(projectId, action),
  envStop: (projectId: string): Promise<boolean> => commands.envStop(projectId),
  envLog: (projectId: string, action: string): Promise<string> =>
    commands.envLog(projectId, action),
  wirelessStatus: (projectId: string): Promise<WirelessStatus> =>
    commands.wirelessStatus(projectId),
  wirelessPair: (
    projectId: string,
    address: string,
    code: string,
  ): Promise<WirelessStatus> =>
    commands.wirelessPair(projectId, address, code),
  wirelessConnect: (
    projectId: string,
    address: string,
  ): Promise<WirelessStatus> =>
    commands.wirelessConnect(projectId, address),
  wirelessDisconnect: (
    projectId: string,
    serial: string,
  ): Promise<WirelessStatus> =>
    commands.wirelessDisconnect(projectId, serial),
  wirelessRun: (
    projectId: string,
    serial: string | null,
  ): Promise<WirelessStatus> =>
    commands.wirelessRun(projectId, serial),
  wirelessStop: (projectId: string): Promise<WirelessStatus> =>
    commands.wirelessStop(projectId),
  wirelessQrStart: (): Promise<WirelessQrPairing> =>
    commands.wirelessQrStart(),
  wirelessQrPoll: (projectId: string): Promise<WirelessQrPoll> =>
    commands.wirelessQrPoll(projectId),
  wirelessQrCancel: (): Promise<null> => commands.wirelessQrCancel(),

  githubDetectCli: (): Promise<DetectedGithubToken | null> =>
    commands.githubDetectCli(),
  githubImportCli: (): Promise<GithubConnection> => commands.githubImportCli(),
};
