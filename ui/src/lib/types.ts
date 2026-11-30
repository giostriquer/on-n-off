export type AgentId = "claude" | "codex" | "antigravity" | "cursor" | "muse";

export type ErrorKind = "cli_missing" | "cli_too_old" | "parse" | "write" | "message";

export type AdapterError = {
  kind: ErrorKind;
  message: string;
  path: string | null;
};

export type Change =
  | { by: "cli"; how: string }
  | { by: "file"; how: string }
  | { by: "refused"; how: string; reason: string };

export type InstallSourceKind = "gitMarketplace" | "folder" | "marketplacePlugin" | "marketplaceSkill";

export type Switch = "plugin" | "skill" | "mcp";

export type Capabilities = {
  pluginSwitch: Change;
  skillSwitch: Change;
  mcpSwitch: Change;
  refusedGlobally: Partial<Record<Switch, string>>;
  install: Change;
  refusedSources: Partial<Record<InstallSourceKind, string>>;
  uninstall: Change;
  uninstallFrom: string[] | null;
  update: Change;
  readsHooks: boolean;
};

export type ItemPlace = { skills: string; agents: string | null };

export type ItemPlaces = { global: ItemPlace | null; project: ItemPlace | null };

export type AgentInfo = {
  id: AgentId;
  displayName: string;
  cliOk: boolean;
  cliError: string | null;
  installGit: boolean;
  installFolder: boolean;
  pluginToggle: boolean;
  readsHooks: boolean;
  capabilities: Capabilities;
  itemRoots: ItemPlaces;
};

export type SkillDto = {
  id: string;
  pluginId: string | null;
  name: string;
  description: string;
  enabled: boolean;
  togglable: boolean;
  origin?: string;
};

export type PluginDto = {
  id: string;
  name: string;
  source: string;
  version: string;
  upstream: string;
  outOfSync: boolean;
  enabled: boolean;
  togglable: boolean;
  skills: SkillDto[];
};

export type McpOrigin = "" | "project" | "plugin" | "local";

export type McpServerDto = {
  id: string;
  name: string;
  system: string;
  source: string;
  enabled: boolean;
  togglable: boolean;
  origin?: McpOrigin;
  pluginId?: string | null;
  projects?: string[];
};

export type HookDto = {
  id: string;
  event: string;
  matcher: string;
  handler: string;
  command: string;
  source: string;
  pluginId: string | null;
  description: string;
  enabled: boolean;
};

export type ProjectDto = {
  id: string;
  label: string;
  path: string;
  branch?: string;
  skillCount?: number;
  mcpCount?: number;
};

export type AgentTabDto = {
  plugins: PluginDto[];
  userSkills: SkillDto[];
  mcpServers: McpServerDto[];
  hooks?: HookDto[];
};

export type FeatureFlags = {
  masterCut: boolean;
};

export type UpdaterBuildInfo = {
  enabled: boolean;
  installerKind: "nsis" | "dmg" | null;
  target: string | null;
};

export type LimitsPollMinutes = 5 | 10 | 15 | 30;
export type GithubPollSeconds = 30 | 60 | 120 | 300;

export type AppSettings = {
  hiddenAgents: AgentId[];
  binaryPaths: Partial<Record<AgentId, string>>;
  automaticUpdates: boolean;
  limitNotifications: boolean;
  limitsPollMinutes: LimitsPollMinutes;
  githubScopes: string[];
  githubNotifications: boolean;
  githubPollSeconds: GithubPollSeconds;
  closeToTray: boolean;
  resetAlerts: Record<string, ResetAlert>;
};

export type ResetAlert = {
  label: string | null;
  maxLeftPercent: number;
  minHoursToRenewal: number;
  automatic: boolean;
};

export type PendingResetSpend = {
  accountId: string;
  dueAt: string;
};

export type DiagnoseCheck = {
  id: string;
  label: string;
  ok: boolean;
  detail: string;
  hint?: string | null;
};

export type ProviderDiagnose = {
  agentId: AgentId;
  binary: string;
  homePath: string;
  checks: DiagnoseCheck[];
};

export type ItemKind = "skill" | "agent";

export type ItemScope = { kind: "global" } | { kind: "project"; projectPath: string };

export type ItemSource = { owner: string; repo: string; ref: string };

export type DepConfidence = "high" | "medium";

export type ItemDependency = {
  pluginName: string;
  kind: ItemKind;
  path: string;
  name: string;
  confidence: DepConfidence;
};

export type MarketplaceEntry = {
  name: string;
  description: string;
  path: string;
  dependsOn: ItemDependency[];
  externalRefs: string[];
  usesPluginRoot: boolean;
};

export type PluginExtra = "commands" | "hooks" | "mcp";

export type MarketplacePlugin = {
  name: string;
  version: string | null;
  description: string;
  supported: boolean;
  source: ItemSource | null;
  skills: MarketplaceEntry[];
  agents: MarketplaceEntry[];
  extras: PluginExtra[];
};

export type MarketplaceInspect = {
  isMarketplace: boolean;
  commitSha: string;
  marketplaceName: string;
  plugins: MarketplacePlugin[];
  hint: string | null;
};

export type ItemPick = { pluginName: string; kind: ItemKind; path: string; source: ItemSource | null };

export type ItemTarget = { provider: AgentId; scope: ItemScope };

export type InstallItemsRequest = {
  source: ItemSource;
  commitSha: string;
  items: ItemPick[];
  targets: ItemTarget[];
  overwriteUnmanaged: boolean;
};

export type ItemOutcomeStatus = "installed" | "replaced" | "skipped" | "conflict" | "failed";

export type ItemOutcome = {
  provider: AgentId;
  kind: ItemKind;
  name: string;
  pluginName: string;
  path: string;
  targetPath: string;
  status: ItemOutcomeStatus;
  reason: string | null;
};

export type InstallItemsResult = { commitSha: string; shaMoved: boolean; outcomes: ItemOutcome[] };

export type ItemUpstream =
  | { state: "unknown" }
  | { state: "current" }
  | { state: "updateAvailable"; commitSha: string; pluginVersion: string | null };

export type ItemStatus = {
  id: string;
  provider: AgentId;
  kind: ItemKind;
  name: string;
  displayName: string;
  targetPath: string;
  installedVersion: string | null;
  installedSha: string;
  modified: boolean;
  missing: boolean;
  upstream: ItemUpstream;
  source: ItemSource;
  pluginName: string;
  upstreamPath: string;
  upstreamUrl: string;
};

export type UpdateItemMode = "overwrite" | "dismiss";

export type SharedReadSource = "accounts" | "limits:claude" | "limits:codex" | "limits:antigravity" | "limits:muse" | "github:prs" | "limits:reset-spends";

export type SharedReadChanged = {
  source: SharedReadSource;
};
