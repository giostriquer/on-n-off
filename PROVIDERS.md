# PROVIDERS.md — how each agent stores what on-n-off reads and writes

One section per provider: home folder, CLI, plugin layout, skills, MCP config, and what the app may
mutate. Adapters live in `src-tauri/src/{claude,codex,antigravity,cursor,muse}.rs`; keep provider
quirks there behind `AgentAdapter`. Each provider's static facts (key, names, binaries, which
screens it has) are one row of the provider catalogue, `src-tauri/src/provider_catalogue.rs`.
Every config change takes one path (`change.rs`): it backs up the files the change touches, then the
adapter's step runs; an on-n-off document edit is written through `ConfigIo` (atomic replace →
validate → rollback from that backup).
Agent homes are real user data — see AGENTS.md "Constraints".

Legend: **verified** = observed on a real machine or in the provider's docs; **code** = what the
adapter assumes today (change the adapter and this file together).

## Common shape

Provider reset and observation timestamps use RFC 3339. Limits compare the instants in UTC and format reset times in the local zone for display. Usage assigns records to days using the bundled IANA rules for the zone supplied by the UI. Cached summaries include the rules version so an update can regroup existing records.

- Home: `~/.<provider>` under `user_home()` — `ON_N_OFF_HOME` overrides the home for **all**
  providers (QA fixtures). `%USERPROFILE%` on Windows, `$HOME` elsewhere. A test build has no
  user home; tests hand each adapter its root. Muse is the exception: its state splits the
  XDG way, so it has a config root and a data root (`paths::muse_config_for` /
  `paths::muse_data_for`, Muse below).
- Plugin id: `<name>@<marketplace>`; `local` when there is no marketplace (`paths::plugin_id_parts`).
- Installed version (`drift::installed`): the version the provider recorded, else the first
  manifest that names one, in the order `.cursor-plugin/plugin.json`, `.codex-plugin/plugin.json`,
  `.claude-plugin/plugin.json`, `.muse-plugin/plugin.json`, `plugin.json`, else a version-looking
  folder name.
- Plugin drift (`drift.rs`; the architecture guide's Plugin drift section): what each listed
  plugin's marketplace offers upstream, and whether the installed version is out of sync with it,
  is answered by one module for every provider. An adapter only declares where its marketplaces
  are (`AgentAdapter::marketplaces`): Claude the known marketplaces (install location, and the
  repository from `source.repo` or `source.url`), Codex its config's marketplaces (a local path, or
  the `.tmp/marketplaces/<name>` clone of a git source, with that source), Muse each marketplace's
  snapshot versions; Cursor and Antigravity declare none, so their plugins never show an upstream.
  A plugin is looked up by its marketplace (the id's `@` part, Muse's credited marketplace) and
  name. On disk the upstream is the marketplace file's version, else the version in the plugin's
  manifest inside the marketplace copy, else a version-looking `ref`; a commit SHA never counts.
  From GitHub (a marketplace whose repository is on GitHub), the marketplace file on its default
  branch (`origin/HEAD`, then `main`, `master`) overrides those versions, and a plugin pinned to a
  commit or tag with no version reads its manifest at that pin. A plugin shows an upstream only
  when it and the installed version are both release versions (a commit SHA, `unknown` or nothing
  is not), and is out of sync when they differ, a leading `v` and case aside. **code**.
- MCP DTO: `enabled` is derived per provider (see below); the UI switch is a config change
  (below), which the adapter's `step` makes.
- Hooks (`hooks.rs`, one module for every provider the way `mcp.rs` is): one row per handler,
  **read-only everywhere** — nothing on that screen is togglable. Scope is the user's own
  configuration plus the **enabled** plugins; project overlays, `settings.local.json` and managed
  settings are deliberately out, so a row can never claim a hook that only fires inside one
  repository. Event names stay in each provider's own vocabulary (Claude's `PreToolUse`, Codex's
  `pre_tool_use`) because the two do not agree. Ids have Codex's `[hooks.state]` shape for both
  providers — `<plugin-id>:<source>:<event_snake_case>:<group>:<index>`, with an empty plugin
  segment for user settings — so Codex's enablement is a lookup rather than a reconstruction. The
  index counts within its event, so an id survives every edit that does not move its entry; two
  event keys that snake_case alike (`Stop` and `stop`) share one key here exactly as they do in
  Codex, and both rows are still listed. A row's command is the raw text of the file, newlines and
  all — the row truncates it and the tooltip shows the whole of it — while a description is
  collapsed to the single line that labels a row. Rows are ordered in Rust and the UI presents that
  order rather than re-sorting: source, then event — both compared lower-cased, with the exact
  spellings breaking a remaining tie (`sort::cmp_plugin_then_name`) — then plugin id, since two
  marketplaces can ship a plugin of one name, then their place in the file, which needs no key of
  its own because the sort is stable and every reader emits rows in file order. A file that will not
  parse contributes no rows instead of failing the tab. Claude, Codex and Antigravity only, which each adapter
  declares in its capabilities (`readsHooks`, below), carried to the screen as
  `AgentInfo.capabilities.readsHooks`; the others say the provider has no hooks rather than showing an empty
  list as if none were configured.
- Capabilities (`capabilities.rs`): what on-n-off can change for a provider is declared once, by
  its adapter's `capabilities()`, beside the methods that make each change, and reaches the UI
  whole as `AgentInfo.capabilities`. Each change is made by the provider's CLI, by an on-n-off file
  patch, or refused with the reason both the change path and the screen give: the change path
  refuses with the declared reason, and every install source passes `Capabilities::admit`,
  which refuses a declared source kind before anything runs. A CLI change is offered only while the
  CLI is found, a file patch always. Each provider's declaration, as Rust writes it, is
  `src-tauri/src/capabilities/fixtures/agents.json`; in short: Claude and Codex make every change
  (Codex its switches by file patch), Antigravity switches no skill, updates nothing and uninstalls
  plugins from its CLI and config folders, Cursor makes no change at all, and Muse switches no MCP
  server and installs from neither a git marketplace nor `npx skills add`. A switch can also be
  refused only in the all-projects view (`refusedGlobally`, with its reason): Claude's MCP switch,
  since Claude Code switches a server off one project at a time (Claude, below). Where a provider puts
  subagents is its item roots (`AgentInfo.itemRoots`, Claude only). `installGit`, `installFolder`,
  `pluginToggle` and `readsHooks` on `AgentInfo` are derived from the declaration and kept for
  older readers; the UI reads none of them. A row of a kind whose switch is refused is never
  `togglable` (`Capabilities::restrict`, in every view, the all-projects view's refusals
  included), so an adapter marks only a single row's own reason (an Antigravity workspace plugin,
  a Claude plugin's skill, a disabled Muse plugin's skill, a Claude local-scope
  server, and Claude's servers inside a project Claude Code has not recorded).
- Config changes (`change.rs`; the architecture guide's Config changes section): every provider's
  switch, install, uninstall and update takes one path, which checks the target against the
  caller's view read locally, backs up the files the change touches (refusing the change when a
  backup fails), runs the adapter's `step` and answers with that view, reading no network. The
  step is the only provider part: its argv, document edit or `npx skills add`, and the files it
  touches, which are the ones backed up (into `~/.on-n-off/backups/<provider>/`, the newest 20 of
  each file kept):

  | | Plugin switch | Skill switch | MCP switch | Install, uninstall, update |
  |---|---|---|---|---|
  | Claude | its documents (CLI) | `settings.json` (patch) | `~/.claude.json`, the project's `disabledMcpServers` (patch; inside a project only) | its documents (CLI) |
  | Codex | `config.toml` (patch) | `config.toml` (patch) | `config.toml` (patch) | `config.toml` (CLI) |
  | Antigravity | its enablement files (CLI) | refused | `config/mcp_config.json` (patch) | its enablement files (CLI; no update) |
  | Cursor | refused | refused | refused | refused |
  | Muse | its documents (CLI) | its documents (CLI) | refused | its documents (CLI) |

  A patch backs up the one file it edits. A CLI change backs up every document the adapter reads
  what the CLI may rewrite from, named once in the adapter and read by its listing from the same
  place: Claude's `Documents` (`settings.json`, `plugins/installed_plugins.json`,
  `plugins/known_marketplaces.json`), Antigravity's enablement files (`antigravity-cli/{config,plugins,settings}.json`
  and `config/{plugins,config}.json`, where `agy plugin enable/disable` writes `config/config.json`) and Muse's
  `Documents` (config `settings.json`, data `plugins/installed.json` and
  `plugins/marketplaces.json`). Each adapter's tests check that every CLI change touches exactly
  those and that its listing reads each of them. **code** (what the adapters assume). An
  `npx skills add` install touches no config file and backs up nothing. A file that does not exist
  yet has nothing to back up.
- Project view (`project.rs`; the architecture guide's Project view section): what a provider reads
  inside a project is declared by its adapter's `projects()` and read the same way for every
  provider. Every row a project brings is never switched; its skills and servers are marked
  `project`, and its skills, servers and workspace plugins have ids prefixed `project:`, except an
  Antigravity workspace plugin's own skills (follow-up below). A skill whose name the view already
  shows is left out, and the first server of an id wins. The projects a provider lists are the
  ones it records, read through the adapter's own path.

  | | Skills, in order (the first is where a project's items go) | Workspace plugins | MCP, in order | Projects listed from |
  |---|---|---|---|---|
  | Claude | `.claude/skills`, `.agents/skills`; subagents `.claude/agents` | — | `.mcp.json`; the project's entry in `~/.claude.json` (`McpSource::ClaudeEntry`: its `mcpServers`, and its `disabledMcpServers`, which turns off every server of the view it names) | `~/.claude.json` `projects` |
  | Codex | `.codex/skills`, `.agents/skills` | — | `.mcp.json`; `.codex/config.toml` `mcp_servers` | `config.toml` `[projects]` |
  | Antigravity | `.agents/skills`, its own scanner (loose `*.md` too) | `.agents/plugins`, `_agents/plugins` | `.mcp.json`; `.agents/mcp_config.json` | — |
  | Cursor | `.cursor/skills` | — | `.mcp.json`; `.cursor/mcp.json` | — |
  | Muse | `.agents/skills`, `.claude/skills`, `.codex/skills` | — | `.mcp.json` | — |

  **code** (Muse's skill dirs **verified**, below). **Open question** (2026-11): every provider
  reads the project's `.mcp.json` (Claude's format) as project MCP, as on-n-off always has; whether
  Codex, Antigravity, Cursor and Muse read that file is not verified. It is kept until checked, and
  dropping it for one provider is one line in its `projects()`. A server from a project's
  `.cursor/mcp.json` keeps the file's `disabled`, while Cursor's own servers always read as on;
  also not verified. **Follow-up**: an Antigravity workspace plugin's own skills keep their path
  ids and name the plugin by its unprefixed id (`ws@workspace` under the plugin
  `project:ws@workspace`), as they always have; whether to prefix them too is open.
- Local items (`item_install/`): on-n-off can copy individual skills (and, for Claude, subagents)
  out of a GitHub marketplace repository without the provider CLI. It downloads one
  `codeload.github.com` tarball, writes the item under `AgentAdapter::item_roots(scope)` (skills:
  `~/.claude/skills`, `~/.codex/skills`, `~/.gemini/antigravity-cli/skills`, `~/.cursor/skills`,
  `~/.config/muse/skills`;
  project scope: the first skill dir of the Project view table; agents: `~/.claude/agents` /
  `.claude/agents`, Claude only), and records provenance (repo, ref, commit sha, plugin version,
  per-file sha256) in `~/.on-n-off/installed-items.json`. Item folders stay byte-identical to
  upstream — no sidecar files, no frontmatter edits — so "modified locally" is a pure hash
  comparison. Replacing or removing an item first copies it to
  `~/.on-n-off/backups/<provider>/items/`. Update checks call
  `api.github.com/repos/{o}/{r}/commits/{ref}` (sha only) and re-download the tarball only when
  the sha moved. Public repositories only. `item_update_status` also returns each item's
  `source` (owner/repo/ref), `pluginName`, `upstreamPath`, and an `upstreamUrl` pointing at the
  installed commit on github.com; the Skills screen shows managed rows as `from owner/repo`
  with that link, opened through the `open_url` command (github.com HTTPS links only, via
  `tauri-plugin-opener`).
- Item dependencies (`item_install/deps.rs`): skills name the sibling skills they drive only in
  prose — neither `SKILL.md` nor `plugin.json` has a dependency field — so `inspect_marketplace`
  scans every text file of each entry for the names (frontmatter name and folder/file name) of
  the other entries in the marketplace and reports `dependsOn` per entry with a confidence:
  **high** when the name is used like a command or identifier (`` `/N` ``, `` `N` ``, `/N` in
  prose, `Skill(N)`, a quoted `"N"` shortly after the word "skill", `skill: N`, `--skill N`, or a
  path into the sibling's folder such as `skills/…/N/` or `../N/`); **medium** when it appears in
  a phrase (`N skill`, `the N`, `run N`, `use N`). Names shorter than three characters are
  ignored, self-mentions are dropped, a same-plugin sibling wins over a same-named entry in
  another plugin, and the highest confidence wins per target. The picker auto-adds high
  confidence dependencies (transitively) when an entry is checked and only hints at medium ones;
  nothing is forced. Each entry also reports `externalRefs` (`../…` and foreign `skills/…` paths
  the local copy will not contain) and `usesPluginRoot` (`CLAUDE_PLUGIN_ROOT` appears), and each
  plugin reports `extras` (`commands`, `hooks`, `mcp` present in the plugin folder or manifest);
  the picker shows these as an advisory pointing at Install plugin. High confidence edges are
  recorded per installed item as `source.dependsOn` (`plugin/kind/path`) in
  `installed-items.json`; older files without the field still load. This is a heuristic tuned
  on real marketplaces, not a contract: expect false positives on generic names and misses on
  unusual phrasing.

- Quota windows (`limits/window.rs`): a Limits reader only maps its provider's answer to facts per
  window — its id, its scope (all models, a named primary group such as Antigravity's `Gemini`, or one model by the name the provider gives it), its
  length when known, the used percent as reported and its reset instant — and
  `QuotaWindow::into_dto` builds every `LimitWindowDto` from them, so the providers cannot
  word or spell a window differently. A model's window is a model window; any other (all models or a named primary group) is a session
  under 24 hours and weekly from 24 hours or of unknown length. The label is `<length> · <scope>`:
  the length `N hour` for whole hours, else `N minute`, and `Weekly` from 24 hours or when unknown;
  the scope `all models` or the model/group name as given (`5 hour · all models`, `Weekly · Gemini`, `30 minute · all
  models`, `Weekly · Fable`, `5 hour · GPT-5.6-Luna`). The used percent is kept within 0–100, and a
  value that is not a finite number reads 0. A reset is spelled in RFC 3339, UTC, to the millisecond
  with `Z` (`2026-08-24T13:59:59.000Z`) whatever the provider sent, the Codex workspace-credit
  share's included, and `windowSeconds` carries the length whenever it is known. A window's id is
  its identity, in snapshots, the limits monitor and the notch; its label is display text, and
  nothing matches a window by it, except loading a remembered Codex file written before the reader
  dropped hidden buckets (Codex, below). What a surface does with a window beyond its kind is the
  window's own data, set by its reader. `role: "innerRing"` marks the window the side notch draws
  as its inner ring: Claude's Fable week, which the Claude reader picks from the payload, a
  per-model kind `weekly_fable` or a `weekly_scoped` limit whose `scope.model.display_name` is
  Fable in any case. The payload names that model by nothing steadier: its `scope.model.id` has
  been null or absent in every report seen, so a renamed model still drops the ring, but only the
  reader, whose tests pin the payload, decides it, never the label. `startsOnFirstMessage` says a
  window has not started and starts with the user's first message: a reader marks the windows
  whose cycle starts that way (Claude's and Muse's sessions, Antigravity's untouched buckets whose `reset_time` is Unix epoch 0, and `QuotaWindow::idle`), and the
  module sets the flag only while such a window is unused and has no reset. Every surface words
  such a window from that flag alone, the card "Starts with your first message" and both notches
  "Starts with first message" (`limits/window_at.rs`). Both fields are left out when unset.
  A reading remembered before they existed gets the flag as its file loads, on every unused session
  without a reset, where its provider's sessions start that way (Limits facts, below); it has no
  role until its account is read again.
  Every window that leaves `limits/` is in range:
  built ones by `QuotaWindow::into_dto`, the Codex sessions merge's included, remembered ones as
  their file loads (`StoredSnapshot::into_dto`), and every read again in `pipeline::finish`; the
  workspace-credit share is clamped at those last two points, since both notches draw it as a window
  and a meter outside 0–100 draws on every surface as unreadable, a dash. Readings written
  before this rule keep the spelling and label they were written with and are read as they are:
  every reset is compared through `ResetInstant`, which reads any RFC 3339 spelling.

- Plans (`limits/plan.rs`): a reading keeps its plan as its reader reported it (`plan`: Claude's
  `max ×5`, `max ×20` or subscription type, Codex's plan id, Muse's tier name), and every reading
  that leaves `limits/` also carries `planLabel`, the text the card shows, and `planCapacity`, the
  multiplier the card order weighs usage left by (absent reads 1). `plan::describe` works both out
  from the provider and the plan, in `pipeline::finish` and as a remembered file loads, and neither
  is filed: Claude `max ×20` is **Max ×20** (20), `max ×5` **Max ×5** (5) and `max` **Max** (5);
  Codex `pro` is **Pro ×20** (20) and `prolite`, in any case and with any space, `_` or `-`, **Pro ×5**
  (5); any other plan is its text with `_` read as a space and its first letter capitalised, with no
  capacity. A tier is its own provider's: Muse's `prolite` is **Prolite**. The same module maps
  Claude's `organizationRateLimitTier` to its plan and lists Codex's workspace plans (credits
  spent, below).

- Per-provider Limits facts: one row each in the provider catalogue (`LimitsFacts`,
  `AgentId::limits_facts`), which shared Limits code asks instead of naming a provider. It names
  the provider's client and vendor, which the read outcome's messages use, and says
  whether a saved profile's first reading inherits the reading its legacy id remembered (Muse,
  a plain yes or no, since the mechanism is the same for any provider); what a remembered file
  changes as it loads (`on_load`: Codex drops its hidden windows, Claude its banked resets, and
  Claude, Antigravity and Muse mark an unused session without a reset as starting with the first message); and
  which implementation, if any, gives the provider each of these: credits spent (Codex), session
  rollouts as extra observations (Codex), banked resets (Codex), the subscription term (Codex:
  asked by the read and shown by the card, one fact), the paid reset offer (Codex) and a desktop
  app with a sign-in of its own, whose account's cards are tagged when it is not the signed-in account and whose cached usage answer gives a card its banked resets (`DesktopApp::Claude`). Each of
  those is a closed enum naming the implementations it has (`BankedResets::Codex`,
  `SubscriptionTerm::Codex`, …), so a row can only name one that exists,
  and the code that runs it matches on it. Exactly one provider banks resets: a compile-time check
  holds `WITH_BANKED_RESETS` to one entry, `BANKED_RESETS_PROVIDER`, whose card the banked reset
  alert judges and whose read the limits monitor watches and repeats before a spend, because the
  alert, its spend and its re-read are Codex's. A saved sign-in's end is no Limits fact: the
  accounts adapters read it and every card reads it as the profile's login state (Saved
  subscription profiles, below). The three card features are written into the
  catalogue fixture as `limitsFeatures`, each the key of the implementation it names, and the
  UI's `LIMITS_FEATURES` is that map, read through `LIMITS_IMPLEMENTATIONS`, the one list of the
  implementations the card model has.

- GitHub pull requests (`github/`, `github_monitor.rs`): the Pull requests screen is not a
  provider and stays outside `AgentAdapter`. It borrows the GitHub CLI's login by running
  `gh auth token --hostname github.com` (found through `cli_locate`, memoised per app run,
  re-read once when GitHub answers 401, never written anywhere) and sends one GraphQL request
  per refresh to `api.github.com/graphql` (authored PRs narrowed by the configured scopes,
  review-requested, direct-review-requested for tagging, assigned; each with the head commit's
  `statusCheckRollup`; ~2 rate-limit points). Contributed PRs, ones someone else opened that carry
  a commit you wrote, add a read of `api.github.com/users/<login>/events` at most once a minute,
  one GraphQL lookup of the pushed branches and found PRs, and a GraphQL check of a found PR's
  commits when its head moved (the lookup 1-3 points, the check about 1 point per PR, at most 10
  per read); they are skipped while fewer than 50 points remain.
  Nothing is written to GitHub. The only on-n-off writes are `~/.on-n-off/github/prs.json` (the
  last good read, shown as stale when a refresh fails, with the merge answers it knows),
  `~/.on-n-off/github/contributions.json` (pushed branches and contributed PRs) and
  `~/.on-n-off/github/monitor.json` (the CI monitor's last-seen rollup per PR). Polling pauses
  until GitHub's reset when a GraphQL reply is rate limited or fewer than 50 points remain. GitHub
  budgets REST core apart, so a rate-limited events read pauses only the events read, and the rest
  of each read carries on. The CI monitor
  watches the PRs Mine lists (the scoped first page of fifty authored ones, plus contributed ones),
  so PRs past that page or outside the scope are not watched. Public and private
  repositories the `gh` token can read; github.com only. **verified** (gh 2.97, macOS,
  2026-08): the token hand-over, the GraphQL reply shape, and the ~2 points per read (via
  `gh api graphql` with `rateLimit { cost }`); **code**: the pause thresholds.

## Claude (Claude Code)

| | |
|---|---|
| Home | `~/.claude` (+ `~/.claude.json` for MCP) |
| Isolated sign-in | `CLAUDE_CONFIG_DIR` selects the temporary account configuration and scoped credential service, and `CLAUDE_SECURESTORAGE_CONFIG_DIR` is removed from the sign-in's environment so an inherited one cannot send the login to the user's own store. A `claude` started for the resolved native store is handed that variable exactly as on-n-off resolved it, as Claude Code hands it to the processes it starts. On macOS the real OS home is retained so the login Keychain remains available; the app does not change Keychain defaults. |
| Account store | The store Claude Code itself reads (`accounts/claude_store.rs`), which the account operations, automatic remembering and the saved accounts' homes read and write, and from which the account listing reads only each sign-in's end date (a saved Claude account's card, below); the Claude usage read itself opens no credential (Usage / Limits, below). Its dirs are the ones Claude Code resolves: the config dir is `CLAUDE_CONFIG_DIR` exactly as set (never trimmed, set even when empty) else `~/.claude`, NFC-normalized; the storage dir, which holds the credentials file and the lock directories, is the config dir unless `CLAUDE_SECURESTORAGE_CONFIG_DIR` moves it (set but empty, back to `~/.claude`); the Keychain entry is `Claude Code-credentials`, suffixed with the first eight hex digits of the SHA-256 of the storage dir when either variable chose it. A dir that is not absolute, an empty `CLAUDE_CONFIG_DIR` included, is refused, since Claude Code would resolve it against a working directory on-n-off cannot know. On macOS the login is its Keychain item, through `/usr/bin/security`, found under Claude Code's own account name (`$USER`, else the login name, else `claude-code-user` when that is not a plain name) and, failing that, under the account a service-only lookup names, which keeps an item an older Claude Code filed under another account resolving. An item that parses as JSON wins even without a token, because Claude Code signs out by emptying it; an item that is not JSON, no item, or a Keychain that cannot be read (denied, unanswered, locked) leaves it to `<storage dir>/.credentials.json`, the only store on Windows. When the Keychain cannot be read and the file holds no document, the Keychain's failure is reported rather than a signed-out user: an intended difference from Claude Code, which reads that case as signed out, because a login may be behind the Keychain and "sign in again" would be the wrong advice. Nothing is written to either store then, since which one Claude Code reads next is unknown. An emptied `claudeAiOauth` (no access token), Claude Code's sign-out, is no login for the account switch either. The signed-in account is the `oauthAccount` record in the identity file Claude Code rewrites at every sign-in: `.config.json` in the config dir when an older Claude Code left one, else `.claude.json` in the config dir `CLAUDE_CONFIG_DIR` chose, or `~/.claude.json`. **code** (2026-09, Claude Code 2.1.282's bundled reader): the dirs, this precedence, the account name, and the lock directories below. on-n-off never renews a Claude login: Claude Code renews each one itself. A write still takes the locks Claude Code takes around renewing and changing its login, so the two take turns: an account change holds Claude Code's refresh lock directories (`<storage dir>/.oauth_refresh.lock`, then the legacy lock beside the storage dir's real path, `<realpath of the storage dir>.lock`, taken in that order) and the identity file's lock, and the credential write holds the `<storage dir>/.storage-write.lock` Claude Code takes around every change to its credentials. Every lock is touched every two seconds while held, as Claude Code touches its own, because nothing under them fits Claude Code's one-minute staleness: the Keychain probe allows 90 seconds for its prompt, the account lookup 30 and the write 20. A lock left behind is broken once stale: a minute for the refresh locks, 10 seconds for the identity file's lock, 15 for the storage-write lock. A lock already held yields to whoever holds it. Every credential write goes through one writer, `claude_store::begin`: it takes the storage-write lock and reads the store under it, so a write is always a change to the document read under that lock. The write is proven before anything is written: the proof refuses a Keychain it could not read or a credentials file that is a link (replacing the link would leave the login where Claude Code no longer looks), and names its temporary `.credentials.json.on-n-off.<random>` so one left by a kill can be told apart. What is left is one `security -U`, or the temporary synced, renamed over the file and its directory synced. |
| CLI | `claude` (`claude.cmd` via npm on Windows) — used for install/uninstall/update/toggle: `claude plugin <action> -s user <id>` |
| Plugins | `plugins/installed_plugins.json` is the truth (version 2, `installPath`, `version`); cache under `plugins/cache/<marketplace>/<plugin>/<version>/`; marketplaces in `plugins/known_marketplaces.json` (+ `plugins/marketplaces/<name>/.claude-plugin/marketplace.json`) |
| Enable state | `settings.json` → `enabledPlugins { "<id>": bool }` |
| Skills | plugin `skills/`; user skills `~/.claude/skills/<name>/SKILL.md` |
| MCP | One module, `claude_mcp.rs`, reads Claude's servers for every view and makes the switch's edit. The user's own: `~/.claude.json` → `mcpServers`. Beside them, each enabled plugin's, merged the way Claude Code 2.1.281 merges them: its root `.mcp.json` (a bare server map, or one wrapped in `mcpServers`) first, then each entry of its manifest's `mcpServers` in order (an object inline, a path inside the plugin, or a list of either), a later server of one name replacing an earlier one; an MCP bundle entry (`.mcpb`, `.dxt`) is skipped, and a path that could leave the plugin (a leading `/` or `\`, a `..` segment, a segment with `:`) is refused by its text on every platform (`plugin_files.rs`, on-n-off's own rule, shared with plugin hook files). Each is `plugin:<plugin>:<server>` with `pluginId` set, `${CLAUDE_PLUGIN_ROOT}` left unexpanded; a disabled plugin contributes none. In the all-projects view, each local-scope server from `projects[*].mcpServers`: one row per definition (name, transport and source), on when any of its projects has it on, `projects` naming them; these are not live there. The one thing that switches a server off is a project's own `projects[<path>].disabledMcpServers`, and only inside that project: Claude Code reads no other list and no `disabled` key (below), naming a server by its name and a plugin's by its scoped name, and `/mcp disable` adds the name to the list of the project it runs in, for a user-scope server too. So in the all-projects view a user's server and an enabled plugin's server read on, and none can be switched there: the adapter declares the MCP switch refused in that view (`refusedGlobally`, with `claude_mcp::SWITCHED_IN_PROJECTS`, which the MCP screen shows as its notice). A project's view drops the local-scope rows, adds the servers its entry keeps after the project's `.mcp.json` ones (the first of an id wins), and reads every row on unless the project's list names it: the user's, the plugins', the `.mcp.json` ones and the entry's own. The project's entry is the one Claude Code keys the view's folder by (`claude_mcp::claude_key`, reading files only): the nearest folder at or above it whose `.git` is a folder or a file; for a linked worktree (a `.git` file whose `gitdir:` names `<common>/worktrees/<name>`, with that folder's `commondir` leading back to `<common>` and its `gitdir` pointing back at the worktree's `.git`), the main checkout (the folder holding `<common>` when it is a `.git`, else the bare repository `<common>` itself); outside any repository, the folder itself. So a repository's subfolders and worktrees read and write the main checkout's entry, and an entry keyed by a worktree or subfolder path, which Claude Code no longer reads, is left alone. The user's and the plugins' servers can be switched there when Claude Code has recorded the project (it has an entry); the switch adds the server's name, or a plugin server's scoped name, to that entry's `disabledMcpServers`, or takes it out, and touches nothing else. A project Claude Code has not recorded shows them unswitchable: Claude Code writes a project's entry whole the first time it records it and reads it as stored, so on-n-off makes no partial one. The project's own servers are never switched (Project view). Until 2026-11 on-n-off read `disabled: true` and a top-level `disabledMcpServers` as off and its switch wrote both, which Claude Code never read; a home that still holds them reads on now, and nothing removes them. **docs** (2026-09, Claude Code plugins reference): the manifest's three forms, `${CLAUDE_PLUGIN_ROOT}`, the scoped name. **code** (Claude Code 2.1.281's bundled reader): the merge order and bundle entries. **code** (2026-11-06, Claude Code 2.1.319 and 2.1.316, the binary `which claude` resolves to, read with `strings` and a byte search, never run): `disabledMcpServers` is read only from the current project's entry (`projects[<key>]`, keyed as below) and filters user, project, local, managed and plugin servers alike; the server schemas (stdio, sse, http, ws, sdk) have no `disabled` key and no MCP code reads one; `/mcp disable` writes the project's list; Claude Code's own bundled guidance says the toggle is per project, even for a user-scope server. **Follow-ups**: Claude Code also normalises the key to Unicode NFC and keeps the worktree's own root when a path on the way is unsafe or a symlink; on-n-off does neither (no NFC normaliser in its dependencies), so a key spelled in another normal form, or such a worktree, is not matched. Claude Code starts a project's `.mcp.json` server only once it is approved (`enableAllProjectMcpServers`, `enabledMcpjsonServers`, `disabledMcpjsonServers` in its settings), which on-n-off does not read, so a pending or rejected one reads on; and where the project's `.mcp.json` and its entry both define a name, Claude Code runs the entry's (local scope wins over project scope) while the view lists the `.mcp.json` one. **verified** (2026-09, real home): a plugin `.mcp.json` as a bare map, both file shapes among marketplace plugins, and local-scope servers under `projects`. |
| Hooks | Read-only, and **merged** across sources rather than overridden: `settings.json` → `hooks`, plus each enabled plugin's hook file — the `hooks` key of `.claude-plugin/plugin.json` (a path, a list of paths, or the events inline) when it has one, `hooks/hooks.json` otherwise. Shape `hooks.<Event>[] = { matcher?, hooks: [{ type, command, timeout?, … }] }`, `type` one of `command`/`http`/`mcp_tool`/`prompt`/`agent` and assumed `command` when absent; one row per handler, with `${CLAUDE_PLUGIN_ROOT}` left unexpanded because expanding it would show a path the file does not contain. There is no per-entry name; a hook file's top-level `description` labels its rows, else the plugin's own. Claude entries have no enable switch, so they are always `enabled: true`. **verified** (2026-09, real home): the plugin file layout, the inline-manifest form, and a top-level `description`. |
| Usage / Limits | transcripts under `~/.claude/projects/**/*.jsonl` (falls back to `~/projects`) plus the copies Claude Code sets aside as `*.jsonl.superseded-<ms>`, one record per `message.id`:`requestId` taking the copy with the most `output_tokens`, one-hour cache writes priced apart from five-minute ones (see the Usage section of `docs/architecture/README.md`). Limits is Claude Code's own usage report (`limits/claude.rs`, `limits/claude_cli.rs`): `claude -p /usage --no-session-persistence --safe-mode --output-format stream-json --verbose`, started for the user's login as the Account store row resolves it but in a config dir of on-n-off's own, `~/.on-n-off/claude-usage`: `CLAUDE_CONFIG_DIR` names that dir, and `CLAUDE_SECURESTORAGE_CONFIG_DIR` keeps the login in the user's store, empty for the default store's unscoped Keychain entry and otherwise that store's own dir, whose hash scopes the entry as before. The report also scans every transcript its config dir's `projects` kept in the last seven days to say what used the limits, with no cache and no switch but an organization's HIPAA policy (`allow_usage_transcript_scan`); in a busy user config dir that is over a gigabyte and up to half a minute per read, in on-n-off's own it is nothing. Every Claude Code the read runs knows the variable: `--safe-mode` arrived in 2.1.169, whose binary already reads `CLAUDE_SECURESTORAGE_CONFIG_DIR`, and an older one is refused for the flag before any login is read. Claude Code makes the config dir itself on its first read, which runs from the temporary dir until then. Claude Code's own profile refresh now lands in that dir's `.claude.json`; the card's account check and plan still come from the user's own `.claude.json`, which the user's own Claude Code sessions keep current. That `.claude.json` also holds Claude Code's usage cache, filed under the account its `oauthAccount` names, which is whichever account first read there: Claude Code never checks that name against the login it runs with. It answers `/usage` from a cache under a minute old without asking Anthropic, from one under an hour old when its request fails, and files a fresh answer under the same name. So before each read on-n-off removes the dir when its `.claude.json` does not name the user's account (user and organization), and Claude Code makes it again for the login it runs with; a dir that cannot be removed fails the read without running Claude Code. A read during which the user's account changed removes the dir too, since that run may have filed one account's answer under the other's name. **verified** (2026-10-06, Claude Code 2.1.291, Windows): right after a switch, the new account's card showed the previous account's report and kept it as its remembered reading; a 20-second-old cache planted under the dir's `oauthAccount` was reported in place of the login's own usage; and an emptied dir was made again under the login's own account in 8 s, with the next read in 1.5 s. **verified** (2026-10-01, Claude Code 2.1.286): the same account's report, `/usage` itself in under 0.4 s instead of 3–20 s, the user's `.claude.json` untouched, and a missing config dir made by Claude Code on the first read. The read runs with stdin closed, `DISABLE_AUTOUPDATER=1`, and without `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN` or `CLAUDE_CODE_OAUTH_TOKEN`, any of which Claude Code would prefer to the store's login. Claude Code answers from `/api/oauth/usage` with no model turn, renewing its login itself when it has to, and reports the answer on its assistant event as `usage_report.rate_limits.limits[]`, the shape `/api/oauth/usage` answers with, which `parse_claude` reads (the older top-level `five_hour` / `seven_day` / `seven_day_<model>` objects are its fallback). The read opens no Claude credential, and on-n-off sends nothing to Anthropic: only the Claude Code it starts does. `--safe-mode` leaves out CLAUDE.md, skills, plugins, hooks, MCP servers and custom commands and keeps the login, so a poll starts none of the user's customizations; without it, a live probe showed the config dir's `SessionStart` hooks running and two of its MCP servers starting. A Claude Code that does not know the flag (older than June 2026; it answers `unknown option '--safe-mode'`) is never run without it, and the card fails with "Update Claude Code: this version cannot report usage without starting your hooks and MCP servers." **docs** (2026-09, code.claude.com CLI reference and "Debug your config"): what `--safe-mode` disables, and that it keeps authentication. **verified** (2026-09-29, Claude Code 2.1.285): the same, live. The card's account is the one the identity file's `oauthAccount` names before the read (Account store, above), which must still name the same user and organization once Claude Code has answered, or the card fails with "The signed-in Claude account changed while its usage was read." Its id is the scoped key (`profile:…`) its saved profile's card has when the organization is known, else the account's own id. The plan is `oauthAccount.organizationType` at its `organizationRateLimitTier` (plan labels, below). When Claude Code prints no report, or one with no window it can read, its `claude auth status --json`, which reads only what is stored and asks Anthropic nothing, tells a store signed out (`loggedIn: false`: the card reads signed out, "Sign in with `claude` to see subscription limits.", and names no account) from a report that could not be had ("Claude Code reported no usage."); a failed exit or no answer within 90 seconds reads "Claude Code could not report usage.", a `claude` that cannot be found reads signed out with "Install Claude Code and sign in with `claude` to see subscription limits." on the signed-in card, naming no account, and "Claude Code is not installed." on a saved one. The deadline is generous because Claude Code killed in the middle of a renewal could lose the refresh token it was just issued. Every other failed read keeps the card's account, so the reading it remembers stands in. The words and the account rule are the read outcome's (`limits/outcome.rs`, see the Limits section of `docs/architecture/README.md`), the same for Codex and Muse: until it, a signed-out or missing Claude Code kept the account its `.claude.json` named, or `default`. The same read serves a saved account in its home and a sign-in's first usage (Saved subscription profiles, below). **verified** (2026-09-29, Claude Code 2.1.284, on this machine): 0 turns, 0 tokens, no API time and no cost; the report, the `oauthAccount` fields and no session transcript. `usage_report` is not in Anthropic's documentation. The report carries no subscription status and no saved resets, so a Claude card shows no subscription status (below), and its **Banked resets** row comes from Claude Desktop's cache, not from a read (Banked resets, below); the banked reset alert and its spend are Codex's alone. Until 2026-09-29 on-n-off read the stored access token itself, asked `/api/oauth/profile` and `/api/oauth/usage?cedar_ember=1&skip_spend=1` with it, and renewed it under Claude Code's refresh locks. Its saved-reset query was answered `cedar_ember: {eligible: false, ineligible_reason: "surface", grants: []}`, while claude.ai's own request for the same account was answered `eligible: true` with one grant (**verified** 2026-09-22), so Anthropic withholds saved-reset status from clients other than its own. The opt-in account manager can also automatically remember verified native logins and activate saved renewable logins through a protected journal; it does not independently renew inactive profiles. A successful live response is authoritative. Verified user/workspace history is a dated fallback when live refresh fails. on-n-off does not read Claude Desktop's organization-only usage history, which cannot be attributed to a user; legacy snapshots remain historical without inferred ownership. A provider failure stays visible as paused refresh status and does not trigger limit notifications. The app never reads Desktop cookies or `Claude Safe Storage`. |
| Live sessions | `~/.claude/sessions/<pid>.json`, written by Claude Code while a session runs: `name`, `entrypoint` (`cli` → Terminal, `claude-desktop` → Desktop, `sdk-*` → SDK), `cwd`, `status` (`busy` → working, otherwise idle), `statusUpdatedAt` / `updatedAt`. A row is listed only while its pid is alive. Read-only; feeds the side notch popover. |
| Desktop account | Read-only: which account Claude Desktop was last signed in to, so the Limits card of that account can say so when it is not the signed-in one. Claude Desktop keeps its own sign-in in its own app data and starts its Code tab with its own token in `CLAUDE_CODE_OAUTH_TOKEN`, which Claude Code prefers to the stored login, so neither its chat nor its Code tab follows an on-n-off switch, a `/login` in the CLI, or a restart; no supported way to switch it from outside exists. `limits/desktop_app.rs` first asks whether Claude Desktop is installed (`paths::claude_desktop_apps_for`: `/Applications/Claude.app` or `~/Applications/Claude.app` on macOS, the per-user `%LOCALAPPDATA%\AnthropicClaude` on Windows, and only the home's own under `ON_N_OFF_HOME`), since uninstalling leaves its data behind, then reads `lastKnownAccountUuid` from `config.json` in its data dir (`~/Library/Application Support/Claude` on macOS, `%APPDATA%\Claude` on Windows; `paths::claude_desktop_data_for`) and nothing else from that file: the same file holds Desktop's encrypted token cache, which is parsed past and never kept, decrypted, logged or sent. The Limits read's column (`limits_refresh::read_column`, through `Cache::served_column`; the column Remove account and Archive account plan from reads no Desktop file) compares it with the signed-in card's account (its legacy id, Claude's user id, when the id is a scoped key; else the id itself), and only when there is a signed-in account does it read the file; when the two differ it sets `desktopAccount` on every column entry of Desktop's account (compared the same way), so one user saved in two organizations tags both, and a Desktop account no card shows tags nothing. It compares users, not organizations, since Desktop chooses its organization inside the app. No installed Desktop, no `config.json`, a malformed one, a blank id, no signed-in Claude Code account, or no home reads as nothing to say. The entry is never written to a snapshot. The id may outlive a sign-out in Desktop (unverified), so the card says Desktop *was last* signed in to that account. **verified** (2026-10-20, macOS): `lastKnownAccountUuid` was the `accountUuid` of one of the user's saved Claude Code accounts, both of Desktop's `claude-code-sessions/<account>/` folders were named by Claude Code `accountUuid`s, and `config.json` was rewritten within minutes of Desktop running, while Desktop's `plan-usage-history.json` samples, which name only an organization, had gaps of up to six days. Windows, its install folder included, is unverified. That card shows a neutral **Desktop** tag (the popover does not). |
| Banked resets | macOS only. Read-only, from Claude Desktop's HTTP cache (`limits/desktop_app/resets.rs` for which resets count, `limits/desktop_app/simple_cache.rs` for the cache entry): how many banked resets (Anthropic's limit resets, `cedar_ember` in its usage answer) Claude Desktop last saw for an account's organization, the soonest date one ends, and when Desktop saw them. No other route gives them: Claude Code shows them only in its interactive `/limit-reset`, its `/usage` report and `get_usage` reply carry none, and Anthropic answers the OAuth usage endpoint for any other client with `ineligible_reason: "surface"` (**verified** 2026-09-22; **code**, Claude Code 2.1.322, 2026-11-10). Desktop asks `GET https://claude.ai/api/organizations/<organization>/usage?cedar_ember=1&skip_spend=1` and Chromium keeps the answer in its Simple Cache under `Cache/Cache_Data` in Desktop's data dir (`paths::claude_desktop_data_for`). The reader opens exactly one file per organization and lists nothing: an entry's file is named by the first eight bytes of the SHA-1 of its key (`1/0/` then the URL), read as a little-endian number and written as sixteen hex digits and `_0`. It refuses a file over 512 KiB, one that does not start with Simple Cache's magic number, and one whose stored key is not that exact key, then decodes the zstd body (256 KiB at most) and reads the response's `date:` header that follows it; without that header the file's modification time says when. A reset counts when the block says `eligible`, and its grant is not `paused`, has started, has not ended and has 1 to 100 `resets_left`; a block with none, a null block (the plain usage answer), `eligible: false`, or anything unreadable shows nothing, never zero. The Limits read's column (`Cache::served_column`, through `desktop_app::annotate`, which also sets the Desktop account tag and does neither for a Desktop that is not installed, since uninstalling leaves its data behind) gives the result to the entry whose organization it is, and only when one entry of the column has that organization, since the answer does not say whose seat it is. A saved profile's organization is its identity's. A signed-in card without a saved profile takes the config's `organizationUuid` only while the config names that card's own account (`claude::signed_in_organization`); a card that names nobody, or one the config no longer names, has no organization and no row. It is sent as `desktopResets` on the column entry (`observedAt`, `availableCount`, `nextExpiresAt`), never as the reading's `resetCredits`: no snapshot keeps it, and the banked reset alert, its spend and the Use banked reset button, which are Codex's, never see it. The card shows a **Banked resets** row with the count, "seen in Claude Desktop <how long ago>" and when the next one expires. Limits: Desktop refreshes that answer only while its Settings → Usage page is open, so a reset used from the terminal stays counted until then. The answer is the one Desktop's own user got: in an organization with several members, an account of another member shows that user's count. The layout is Chromium's own, and a change to it makes the row disappear. A change to Desktop's request leaves the last answer under the old key, which keeps showing with its age until Chromium evicts it or its soonest reset ends. **verified** (2026-11-10, macOS, a Desktop cache of 31,802 entries: the file names of five usage entries matched the rule, and the reader returned the count and date of the raw entry). Windows is not read (`resets::attach` returns at once off macOS): whether Desktop's cache there is a Simple Cache is unverified. |
| Togglable | plugins (via CLI), user skills, MCP inside a recorded project |

## Codex

| | |
|---|---|
| Home | `~/.codex`; shared skills also in `~/.agents/skills` |
| Isolated sign-in | `CODEX_HOME` selects the temporary home. It has no `config.toml`, so the file store is selected and `codex login` writes the sign-in's own `auth.json` there: nothing outside the home is left to remove. |
| Account store | `cli_auth_credentials_store` in `config.toml` selects where the signed-in login lives (`accounts/codex_store.rs`): `file`, the default, is `auth.json`; `keyring` is the OS credential-store item `Codex Auth` under `cli|` and the first sixteen hex digits of the SHA-256 of the home's canonical path, read and written through `/usr/bin/security` on macOS; `auto` is that item when there is one and the file otherwise. Any other backend, and a config naming a `profile`, defer to the official client. A switch writes the login back verbatim. |
| CLI | `codex` (npm) — install/uninstall through the CLI |
| Config | one file: `~/.codex/config.toml` — `[marketplaces.<name>]`, `[plugins."<name>@<mkt>"] enabled = bool`, `[[skills.config]] path/enabled`, `[mcp_servers.<id>] ... enabled = false` |
| Plugins | cache `plugins/cache/<marketplace>/<plugin>/<newest dir>`; marketplaces cloned under `.tmp/marketplaces/<name>` for git sources |
| Enable state | all in `config.toml`; app patches with `toml_edit` (the document edits of the Codex step, `codex.rs`) |
| Skills | plugin `skills/`; user skills `~/.codex/skills` and `~/.agents/skills`; per-path enable rows in `[[skills.config]]` |
| Hooks | Read-only. Four sources: `~/.codex/hooks.json`, the `[hooks]` table of `config.toml`, each enabled plugin's `.codex-plugin/plugin.json` `hooks` (a path or the events inline, which may be wrapped in a second `hooks` key), and the legacy top-level `notify` argv, listed as a `Notification` row. There is **no** default plugin file: a plugin that serves both providers keeps Claude's entries in `hooks/hooks.json` and names its Codex file separately, so defaulting would list Claude's events under Codex. An `mcp_tool` handler shows `<server> · <tool>` in place of a command line. Enablement and trust live in `[hooks.state."<plugin-id>:<source>:<event_snake_case>:<group>:<index>"] { enabled, trusted_hash }`, looked up by the row's own id; a state entry that only records a hash is trusted, not disabled, and a key that matches nothing leaves the row enabled — which is what Codex does with an entry it has no state for. **verified** (2026-09, real home): the state key for plugin sources, for a plugin naming a file (`<id>:hooks/codex.json:session_start:0:0`) and for one holding its events inline (`<id>:plugin.json#hooks[0]:stop:0:0`), both manifest forms, and `notify`; **code**: the key Codex would write for `hooks.json` and for the `[hooks]` table, which has not been observed. |
| Usage / Limits | transcripts under `~/.codex/sessions/**` and `~/.codex/archived_sessions/**`, where Codex moves an archived session's rollout. Limits starts `codex app-server --stdio` through the GUI-safe CLI resolver, fixes `CODEX_HOME` to the provider home, and speaks to it through the JSON-line session (`json_line_session.rs`: JSON-RPC without the `jsonrpc` member, one 30-second deadline and a 1 MiB line limit for the whole session); it completes the documented initialize handshake, then calls `account/read` and `account/rateLimits/read`, whose `rateLimitResetCredits` gives the banked reset count and, for each reset, its `status`, `expiresAt` and the backend's display `title` (such as "Full reset"). The card shows the soonest expiry among the available ones; when the count is more than one and more than one of them is still ahead, the **Banked resets** row lists each instead, soonest first, with its title and when it lapses, and a reset that never expires last. The list stops at the count, as the list of resets Codex's own TUI offers stops at it (`codex-rs/tui` `reset_credit_options`, `rust-v0.159.1`), since the backend can list resets the count leaves out. **code** (2026-09, openai/codex at `rust-v0.159.1`: app-server-protocol v2 `RateLimitResetCredit.title` and backend-client `RateLimitResetCreditDetails.title`). A successful read whose `rateLimitResetCredits` is null keeps the count the card already had. A saved-account refresh reads the count from the same backend body app-server does, `GET /backend-api/wham/usage`'s top-level `rate_limit_reset_credits.available_count`, and only when it is positive also asks `GET /backend-api/wham/rate-limit-reset-credits` for each reset's `status`, `expires_at` and `title`; that detail read never decides the refresh, and without it the count stands without an expiry, as in app-server. A count that is not a whole number of at least zero is unknown. The remembered snapshot applies the same rule on disk, so a read that cannot tell the count never erases the stored one. A remembered count stops at its soonest known expiry: once `nextExpiresAt` has passed, at least one reset has lapsed and what is left is unknown, so loading the snapshot drops the count, a read that cannot tell the count does not write it back, and a card already on screen hides the row and the spend button, until a read answers again. A count with no known expiry is kept. **code** (2026-09, openai/codex at `rust-v0.155.1`: `backend-client` `RateLimitStatusWithResetCredits` and `rate_limit_reset_credits_url`, app-server `account_processor` falling back to the usage count when the detail read fails); **verified** (2026-09-22, seven saved accounts on this machine, on-n-off's own User-Agent): every usage body carried the count and every detail read answered. A banked reset is spent by hand from an explicit click on the signed-in account's card, confirmed in a dialog, through `account/rateLimitResetCredit/consume`, after on-n-off confirms that the native login is the card's account both before app-server starts and once it has loaded the login. A click is never refused for how much of the limit is left: with more than 5% of the current limit left (what is left of the fullest weekly or five-hour window), more than the lower share the account's banked reset alert names, or no telling how much, the dialog warns before it is confirmed. Codex's own app refuses instead ("Allow Codex to use resets": a reset is used only when explicitly requested, with 10% or less remaining, and never automatically; **observed** 2026-09-29 in the Codex app's settings); on-n-off warns, on the user's decision (2026-10-01). A **banked reset alert** is an opt-in per Codex account, set from its card's menu: the limits monitor acts once per weekly cycle when two polls in a row find the signed-in account at the alert's share or below (1 to 5%, default 5%), with its weekly window at least the alert's hours from renewing (default 24) and a banked reset that has not lapsed. It either notifies, or, set to use the reset automatically, notifies that the reset will be used in ten minutes; the card shows the waiting spend with a Cancel until then. At that time the monitor reads Codex afresh (a forced app-server read) and spends the reset through the same path a click takes, with a new idempotency key, only if that read still finds the signed-in account low in the same cycle; a forced read that fails, or that finds no `codex` to ask, leaves the spend waiting for one that answers, and only a read in which Codex answered that nobody, or an API-key login, is signed in keeps the reset as no longer needed. Unlike a click, the spend then reads `account/rateLimits/read` again in the same app-server session, after the identity check and before the consume, and refuses above the alert's share or when it cannot tell what is left. A waiting spend is held in memory, so quitting on-n-off cancels it; one found more than fifteen minutes past its time, as after the computer slept, is kept; a reset used by hand from the card clears it; and a failed spend is not retried. Codex's own app chooses never to use a reset automatically; on-n-off does so only for an account the user set to. The card keeps one idempotency key until Codex gives a definite answer, so retrying a failed attempt cannot spend a second reset, and the shared Codex read is refreshed after every attempt, failed ones included. A business workspace pools its credits, so a member's own `credits.balance` reads 0; the member's share of the pool is Codex's spend control, which app-server reports on the main bucket as `individualLimit` (`limit`, `used`, `remainingPercent`, `resetsAt`) with `spendControlReached`, and the usage body as `spend_control` (`reached`, `individual_limit` with `limit`, `used`, `remaining_percent`, `reset_at`). on-n-off shows it as a **Workspace credits** meter row: how much of the share is used, what is left of it, and when it resets. The side notch draws the same share on the Codex cell's inner ring, as it draws Claude's Fable window, with the weekly limit still on the outer ring. The amounts are strings that may carry decimals, read only when they are finite numbers of at least zero, as Codex's own status line requires. The meter is Codex's own too, worked out once by the reader: full once `spendControlReached`, otherwise 100 less `remainingPercent` (`remaining_percent` in the usage body) when that is a number from 0 to 100, as the TUI's status line computes it, otherwise what is used of the limit, with a share of nothing full. The own balance is left out while it reads 0 beside a share. `spendControlReached` without an `individualLimit` says a limit was reached without saying which or how much, and is not shown. A remembered share, like a remembered balance, fills a read that reports none. Once its reset has passed, the share has renewed and reads as a quota window past its reset does: nothing used, and when it reset. It is not dropped, because the own balance of 0 it stands in for would come back. **code** (2026-09, openai/codex at `rust-v0.155.1`: `backend-client` `map_individual_limit`, `SpendControlLimitDetails`, app-server v2 `SpendControlLimitSnapshot`, the TUI's `format_credit_amount`); **corrected** (2026-09-24, one business member's account): that account has no per-member cap, so `individualLimit` is null and no share is shown; the figure its workspace analytics page shows is credits *spent*, below. A workspace member's **Credits spent** row is what the Codex app's "Credit usage history" shows a member: `GET /backend-api/wham/usage/daily-workspace-user-token-usage-breakdown?start_date=&end_date=&group_by=day`, sent with the same `Authorization: Bearer` and `ChatGPT-Account-Id` headers as `wham/usage`, for the 30 UTC days up to today (`start = today − 29`). Each day's spending is the sum of its `models[].credits`, as the app's own parser sums it, and only a response whose `units` is `credits` is read; the card leads with the last 7 days and notes the last 30. The response's `data_freshness_ts`, which can trail the read by hours, is kept with the figure but not shown on the card. It is asked only for a workspace plan, the ones Codex's `PlanType::is_workspace_account` counts (team-like, business-like, education-like and enterprise), and like the banked-reset detail read it never decides the usage read: a refusal or any other failure only leaves the figure out. The workspace-wide `daily-workspace-user-credit-usage` endpoint the app's admins read answers a member 403 and is not used. A saved account asks with its saved login's access token. The signed-in account's card, which app-server reads without handing over a token and whose saved shadow is never polled, asks with the native login's access token: on the user's decision (2026-09-24, extended to the term on 2026-09-25) these read-only GETs are the exception to Codex alone making requests for the signed-in account. The identity check's one read of the native store, `accounts/codex_store.rs` `metadata_and_access`, also hands over that login's access token alone (never the refresh or id token), as an `AccessToken` that can only be read back as the header value, so neither read costs a read of its own. After app-server's read and that check, the gate both Codex reads ask their backend figures through (`limits/codex.rs` `backend_figures`) uses the token only for the card's account, one read-only GET per figure: the term (Subscription dates, below) and, only on a workspace plan, this spending read. A read that fails backs off per account through `limits_refresh::failure_backoff` ([shared-reads.md](docs/architecture/shared-reads.md#the-mechanism)), so a failing endpoint costs at most one request (bounded by the 10-second HTTP timeout) per backoff period. A read on a workspace plan that could not tell what was spent, failed or backing off, keeps the remembered figure; a read on any other plan drops it, so an account that moves to a personal plan loses the stale figure. A figure without a freshness time is dated when it was read. The own balance of 0 is left out beside it, and a remembered figure fills a read that reports none, like the other figures. **code** (2026-09, openai/codex at `rust-v0.156.1`: `codex-rs/protocol/src/account.rs` `is_workspace_account`, the desktop app's usage-history query and parser); **verified** (2026-09-24, against one business member's account: the 7-day sum matched the Codex app's analytics). Only an explicit UI refresh sets `refreshToken: true`; Codex owns OAuth, token refresh and credential writes, and every network request for the signed-in account except the spending GET above and the term GET below. Limits receives identity metadata from the account subsystem before and after the handshake, rejecting a changed user or workspace ("The signed-in Codex account changed while its usage was read."). A failed read keeps the account that metadata names before the handshake (`limits/codex_app_server.rs`), so the reading it remembers stands in on the signed-in card and on the notch, under the email its remembered reading has, since only app-server's answer carries the email; until the read outcome module (`limits/outcome.rs`), a failed Codex read named no account, which left an empty failed card beside the same account's remembered one and a dash on the notch. An `account/read` with no account reads signed out ("Sign in with `codex` to see subscription limits."), an API-key login or another account type unsupported, a `codex` that cannot be found signed out with "Install Codex CLI and sign in with `codex` to see subscription limits." (it once failed the card, which backed off and dropped the account), an answer with nothing observed "Codex CLI reported no usage." (it once read as an empty card), and any other app-server failure in its own words; signed out and not installed name no account. That subsystem resolves native file/keyring/auto storage and returns only the user/workspace observation key; no other credential bytes leave it, and the access token leaves it only through `codex_store::metadata_and_access`, for the spending and term GETs. The separate subscription-date reader also decodes `tokens.id_token` for account-matched `chatgpt_subscription_active_until` and `chatgpt_subscription_last_checked` claims. A future date is labeled cached Paid through, never renewal or cancellation; elapsed dates are unavailable. Multi-bucket app-server results and remembered per-account snapshots use canonical window ids, durations, reset instants, and per-window observation times. Codex reports some buckets no surface shows: its internal `base_model_inference` and `codex_bengalfox` buckets, matched by the id the reader gives their windows (`extra:<bucket>` or `extra:<bucket>:<slot>`), and the reserve and the retired Spark preview, matched by the bucket's whole model name, `limitName` (`gpt-reserve`, `gpt-5.3-codex-spark`, trimmed, in any case; `Team · GPT-Reserve` is another model). The reader (`limits/codex.rs`) drops them from its window facts as it parses, by id and typed scope, for signed-in and saved reads alike, and loading a remembered Codex snapshot drops them from files written before it did, reading the model name back from the stored label by the label grammar (Common shape), the only place those files kept it; so the cards, the account list, the limits monitor and both notches only ever see the windows a surface shows. Recent session `token_count.rate_limits` events can advance only a remembered account, and only when window id/kind, duration, and reset instant (within two seconds, `ResetInstant`) identify exactly one quota window; ambiguous observations are ignored. The event's windows are read into the reader's own `RateLimitWindow` and built by its main-bucket builder (`limits/codex.rs` `main_windows`), keeping those with a length and a reset, so the advanced window has the id, kind, label, range and reset spelling a read gives it. The signed-in account's usage read has no fallback to the private ChatGPT usage endpoint; the spending and term GETs are the only ChatGPT backend requests on-n-off makes for it. The same response carries `rateLimitUpsell`, a banner the backend owns entirely: the app-server forwards it as untyped JSON (its nested keys stay snake_case) or nulls it when the account does not match the active login. on-n-off reads exactly one thing out of it — the call to action whose `action` is `buy_reset` — and shows it as a **Paid reset** row with the price, when the banner names one under `price.{amount_minor_units,currency}`. A currency is read only as three ISO 4217 letters and an amount only as a whole count of minor units within a sane bound; anything else leaves the offer priceless rather than the row absent. Nothing is ever bought, linked or opened: the purchase lives on the provider's own site. The offer is never written to a snapshot, never merged from a remembered read and never counts as an observation, because it is withdrawn the moment the account is under its limit again. **verified** (2026-09, openai/codex at `rust-v0.154.0` and the installed binaries' own generated bindings): `rate_limit_upsell` is `Option<serde_json::Value>` on the app-server response, gated all-or-nothing by an account match, with an in-repo test pinning verbatim passthrough; **code**: the `buy_reset` action and the `price` object, which the ChatGPT desktop app parses from the same backend payload, have not been observed on this machine. |
| Subscription dates | **Code; undocumented provider data:** two sources. The term comes from `GET https://chatgpt.com/backend-api/subscriptions?account_id=<workspace>` with the login's own access token, the endpoint ChatGPT's billing settings read (`limits/renewal.rs`): `active_until`, `will_renew`, and a note from `cancellation_outcome`, `entitlement.cancels_at`, `entitlement.is_delinquent` or `entitlement.scheduled_plan_change`. Every Codex card asks, during its usage read, with the signed-in login's token after the app-server identity check and a saved profile's token from the vault; an answer stands for a day, a failure backs off like the spending read, and the card keeps the term it remembers in its snapshot. The fallback is the login's ID token: `chatgpt_subscription_active_until` and `chatgpt_subscription_last_checked` under its `https://api.openai.com/auth` claims, read locally (`subscription.rs`), which says how long the plan is paid for and nothing about renewal. Nothing is persisted but the term beside the card's other figures. Until v0.18.1 a macOS helper read the term from the browser's ChatGPT session instead; it needed the browser's Keychain item, which asked again on every ad-hoc build, and could only ever see the one account the browser was signed in to; the dates it kept under `~/.on-n-off/subscriptions/` are removed once at startup. |
| Live sessions | One rollout file a session, `~/.codex/sessions/YYYY/MM/DD/*.jsonl`, its dir dated by the session's local start date. Its first line, `type: session_meta`, names the session: `payload.id` (else `payload.session_id`), the workspace `payload.cwd`, and the place from `payload.originator`, ignoring case (containing `desktop`, as `Codex Desktop` does → Desktop; containing `vscode`, or `payload.source` `vscode` → VS Code; otherwise Terminal). A turn's markers are `event_msg` lines whose `payload.type` is `task_started` (start) or `task_complete` / `turn_aborted` (end). No registry. Read-only; read by the dated rollout reader shared with Muse (`side_notch/sessions/rollouts.rs`), whose walk, cap, tail and working rule are in [side-notch.md](docs/architecture/side-notch.md#live-sessions); feeds the side notch popover. |
| Togglable | plugins, skills, MCP — all file patches |

## Antigravity (Gemini CLI family)

| | |
|---|---|
| Home | `~/.gemini`; CLI state in `~/.gemini/antigravity-cli/` |
| CLI | `agy` — Windows native installer puts it in `%LOCALAPPDATA%\agy\bin` (**verified**); macOS native installer puts it in `~/.local/bin/agy` (**verified** 2026-11, `agy` 1.5.20) |
| Plugins | `antigravity-cli/plugins/*` (source `cli`) and `config/plugins/*` (source `config`, where `agy plugin install` installs plugins, **verified** 2026-11); manifest `plugin.json` `version` and `disabled` default are honoured; enablement merged from `antigravity-cli/{config,plugins,settings}.json` and `config/{plugins,config}.json` (`agy plugin enable/disable` writes `config/config.json` `plugins.<dir>.enabled`, **verified** 2026-11). Both `cli` and `config` sources are togglable and uninstallable through `agy plugin`. |
| Skills | `antigravity-cli/skills`, `config/skills`, `skills`, and shared `~/.agents/skills` (own frontmatter scanner, deduplicated by id and lower-cased name) |
| MCP | `~/.gemini/config/mcp_config.json` → `mcpServers`, `disabled: true` honoured; app patches that file (the document edit of the Antigravity step, `antigravity.rs`) |
| Hooks | Read-only (`readsHooks: true`). Merged from `~/.gemini/config/hooks.json`, `~/.gemini/antigravity-cli/hooks.json`, and each enabled plugin's root `hooks.json`. Format is `{ "<hook-name>": { "enabled"?: bool, "description"?: string, "<Event>": [...] } }` where event entries are either direct handlers (`{ type, command, timeout? }`) or matcher groups (`{ matcher?, hooks: [...] }`). Disabled hook groups keep their rows with `enabled: false`; disabled plugins contribute no hooks. **verified** (2026-11, `agy` 1.5.20, macOS, via `agy -p /hooks --output-format json`). |
| Usage / Limits | Usage: transcripts under `~/.gemini/antigravity-cli/brain/<conversation-id>/.system_generated/logs/transcript.jsonl` (`transcript_full.jsonl` twins beside them are skipped so turns are never double-counted). One record per `PLANNER_RESPONSE` step with non-zero tokens, keyed by `<conversation-id>:<step_index>`. Top-level `input_tokens` is already uncached input (separate from `cache_read_tokens`, **verified** 2026-11 on real `agy` 1.5.20 transcripts), beside `output_tokens` and `thinking_tokens` (capped at `output_tokens`). Model is tracked from `USER_INPUT` `Model Selection` setting-change lines (effort suffix stripped and slugified, e.g. `Gemini 2.5 Pro (High)` → `gemini-2.5-pro`); subagent conversations lacking a model selection fall back to `"antigravity"`, which stays unpriced on purpose. Parser v4. Limits (`limits/antigravity.rs`): runs the official CLI `agy -p /usage --output-format json` (and best-effort `agy -p /credits --output-format json`, ignoring errors and hiding zero balances) with stdin closed, `AGY_CLI_DISABLE_AUTO_UPDATE=true`, `AGY_CLI_OSC7501=off`, and a 30-second deadline. Opens no Google credential, calls no undocumented or private Google API, and spends 0 model turns and 0 tokens (**verified** 2026-11, `agy` 1.5.20, macOS). Maps only Gemini model groups (`"Gemini Models"` or `gemini-*` bucket IDs) to primary weekly/5h windows (`Scope::Primary("Gemini")` → `Weekly · Gemini`, `5 hour · Gemini`), skipping third-party model groups such as `"Claude and GPT models"`; untouched buckets whose `reset_time` is Unix epoch 0 (`1970-01-01T00:00:00Z`) carry no reset and set `startsOnFirstMessage: true`. Missing `agy`, signed-out, API-key, rate-limited, and older CLI versions without `/usage` are classified through the shared read outcome (`limits/outcome.rs`). Saved accounts are not offered (`saved_accounts: false`). |
| Live sessions | Presence locks under `~/.gemini/antigravity-cli/presence/<conversation-id>.lock` plus recently modified `~/.gemini/antigravity-cli/brain/<conversation-id>/.system_generated/logs/transcript.jsonl` (within 60 minutes). Subagent directories without a presence lock and without a `USER_INPUT` line are skipped. Tail turn state infers `Working` (open user turn, generic step, or planner response with `tool_calls` within 15 minutes) vs `Idle` (closed planner response). Read-only; feeds the side notch popover. **verified** (2026-11, `agy` 1.5.20, macOS). |
| Togglable | plugins (`cli` and `config`, via CLI), MCP |

## Cursor

| | |
|---|---|
| Home | `~/.cursor` (`cli-config.json`, `plugins/`, `skills/`, `skills-cursor/` = built-ins, `projects/<slug>/` = per-project CLI state, `agents/`, `plans/`) |
| CLI | **`agent`** (canonical, verified `agent --version` = `2026.08.11-…`); `cursor-agent` is the legacy alias. Windows: `%LOCALAPPDATA%\cursor-agent\{agent,cursor-agent}.cmd` (+ `.ps1`, `versions\<v>\`), installer `irm 'https://cursor.com/install?win32=true' \| iex`. Unix: `~/.local/bin/agent` → `~/.local/share/cursor-agent/versions/<v>/…`, installer `curl https://cursor.com/install -fsS \| bash`. **Name clash:** other products (Grok CLI: `~/.grok/bin/agent.exe`) also install `agent`, so `cli_locate::find_cursor_cli` only accepts an `agent` whose path (or symlink target) contains a `cursor-agent` folder, or a launcher literally named `cursor-agent`. `cursor` on PATH is the **editor**, not the CLI. |
| Plugins | `plugins/local/<name>/` (manifest directly in the folder; docs recommend a symlink to the repo) and `plugins/cache/<marketplace-name>/<plugin>/<commit-sha>/` — note the extra **version level**; older commits are kept, finished downloads carry `.cache-complete`. Adapter picks complete → highest manifest version → newest manifest. Marketplace checkouts: `plugins/marketplaces/<host>/<owner>/<repo>/<sha>/.cursor-plugin/marketplace.json`. Installed/enabled state lives in the IDE's SQLite (`state.vscdb`, key `cursor.plugins.installedIds.*`, numeric marketplace ids) — not on disk in a file → plugins are listed **read-only** (`togglable: false`). |
| Skills | plugin `skills/`; user skills `~/.cursor/skills/<name>/SKILL.md`; `skills-cursor/` are Cursor's managed built-ins and are skipped |
| MCP | global `~/.cursor/mcp.json` (`mcpServers`, `command/args/env` or `url/headers`), project `.cursor/mcp.json`. **Listed read-only** (`enabled: true`, `togglable: false`; the adapter declares the MCP switch refused with `cursor::MCP_READ_ONLY`, which `set_mcp_enabled` answers and the MCP screen shows as its notice, pointing to the Cursor app / `agent mcp enable|disable`). Reason (verified 2026-08-18): Cursor never reads a `disabled` key from `mcp.json` — the CLI keeps per-project lists in `~/.cursor/projects/<slug>/mcp-approvals.json` / `mcp-disabled.json`, the IDE keeps its own state — so the earlier file-patch toggle (0.1.2–0.1.3) had no effect. |
| CLI config | `~/.cursor/cli-config.json` (permissions, approval mode); `CURSOR_CONFIG_DIR` relocates it but **not** the per-project state under `~/.cursor/projects/`; any CLI run touches `~/.cursor/statsig-cache.json` |
| Usage / Limits | not covered (Cursor tab reads inventory only) |
| Hooks | None. |
| Togglable | nothing (inventory only) |

## Muse (Muse Code)

| | |
|---|---|
| Home | Split the XDG way on every Unix, macOS included: config `$XDG_CONFIG_HOME/muse` else `~/.config/muse` (`settings.json`, `auth.json`, user skills), data `$XDG_DATA_HOME/muse` else `~/.local/share/muse` (plugins, sessions, runtime registry). Only absolute XDG values count; `ON_N_OFF_HOME` suppresses inherited XDG overrides for QA. Inventory, limits, usage and live sessions share this resolution. **verified** (2026-10, real home and throwaway `HOME`/`XDG_*` fixtures): both dirs, XDG winning, and `muse init` writing only `AGENTS.md`. **code** (assumed): the Windows split, config `%APPDATA%\muse`, data `%LOCALAPPDATA%\muse`, which no Windows machine has confirmed. |
| CLI | `muse` — a launcher script in `~/.local/bin` that fetches a versioned real binary (`muse-bin-<version>`). Used for every plugin/skill write, always with `--json`: `muse plugins enable\|disable\|remove\|update <name>`, `muse plugins install <path>\|<name>@<marketplace>`, `muse plugins marketplace update <name>`, `muse skills enable\|disable <id> --scope user\|plugin`. **verified** (2026-10, throwaway home): each argv end to end, including that a disabled plugin's skills are not selectable until it is enabled again. A git marketplace cannot be added from the install sheet (`muse plugins marketplace add` needs a name it does not collect), so the adapter declares that source kind refused (`installGit` false) with a reason naming the command; npx-skill sources are refused the same way. The install sheet still opens for Muse (folders, `name@marketplace` and copying a GitHub marketplace's skills all work): a refused source shows its reason in the sheet and cannot be submitted, and so does adding a GitHub repository as a marketplace. Until v0.38.5 the whole sheet was disabled for Muse. |
| Isolated sign-in | `muse login` in the temporary home with `HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `TBH_CREDENTIAL_BACKEND=file`, so the login lands inline in that home's `auth.json` and the global Keychain item is untouched. Without a terminal it opens no browser and asks for no Enter: it prints "Open this page to sign in:", the device-code page `https://auth.meta.com/oauth/device/?code=…` and the code on stdout, then waits for approval. on-n-off opens the first `https://auth.meta.com/` line in the default browser (`accounts/muse.rs` `sign_in_page`); a page that cannot open ends the sign-in at once. **verified** (2026-10-17, macOS, Muse 1.4.10, with stdin closed and with an Enter sent: the same output and no prompt); the Windows output is assumed to match. |
| Plugins | Data `plugins/installed.json` is the truth (`version`, `plugins.<id>` = id, display name, version, `enabled`, `trust`, `source.{provenance,path}`, `cache_path`, `manifest_family`; a malformed file is a parse error). Package copies under `plugins/cache/local/<id>/<sha>/package`. Marketplaces in `plugins/marketplaces.json` (`source{kind,path}`, `snapshot_path` — absolute **or relative to the data root**, both **verified** 2026-10) with `plugins/marketplaces/<name>/snapshot.json` (`plugins[].name/version`). A plugin's marketplace is credited only when the snapshot lists it *and* its recorded source path sits inside the marketplace's own source; the snapshot version is the upstream the update badge compares against. Bundled plugins (a `threejs` shows in `muse skills list` with no installed record) are not listed, as Cursor's built-ins are not. |
| Enable state | Plugins: the record's own `enabled`. Skills: config `settings.json` → `skills.activation.<scope> { "<display path>": "on" \| "off" \| "user-invocable-only" }`, where the display path is `plugin://<plugin>/skills/<rel>/SKILL.md`, `$CONFIG_DIR/skills/<name>/SKILL.md` or `$HOME/.agents/skills/<name>/SKILL.md`. Skills of a disabled plugin are inactive and cannot be toggled until the plugin is enabled. Otherwise only `off` reads disabled; a user-invocable-only skill counts as enabled because the row has one bit. Skill rows carry Muse's own ids (`plugin:<plugin>:<name>`, bare name for user skills), which is what the CLI toggles take. **verified** (2026-10, throwaway home): the three activation values and both key forms. Bundled skills (`bundled://…`, toggled by Muse with `--scope built-in`) are not listed. |
| Skills | Plugin `skills/` (scanned; the manifest's `capabilities.skills` is not needed to find them); user skills `$CONFIG_DIR/skills/<name>/SKILL.md` — where `muse skills install` writes (**verified**) — and the shared `~/.agents/skills`, the config copy winning a name both hold. Project scope: `.agents/skills`, then the foreign `.claude/skills` and `.codex/skills` Muse also reads (**verified** 2026-10 with `muse skills list --source project`); there is no `.muse/skills`. |
| MCP | Config `settings.json` → `mcpServers`. **Listed read-only** (the MCP switch declared refused with `muse::MCP_READ_ONLY`, the refusal and the MCP screen's notice, like Cursor's): Muse has no MCP enable/disable CLI (only `muse mcp login\|logout`) and no documented disable key on-n-off could patch truthfully. Plugin-declared servers are not read. |
| Hooks | None (`readsHooks` false in its capabilities). Muse plugins can carry hooks, but on-n-off reads no Muse hook source. |
| Usage / Limits | Usage: transcripts under data `sessions/YYYY/MM/DD/<id>/session.jsonl` (subagent transcripts nested as `<id>/subagent/<child>/session.jsonl` count too). One record per `payload.event.kind === "model_completed"` line, which carries `model` and its `usage`; its `goal_usage_attribution` twin line (quantity only, no model) is skipped, so each call counts once. `recorded_at` is epoch **microseconds**; the session id is the line's `stream.id`; the line's own `id` is its copy-group key. Meta reports the cached share inside `input_tokens`, so uncached = input − `cache_read_tokens` (or `cached_tokens` when no read split) − `cache_write_tokens`. No reported cost; the shared LiteLLM table prices Muse, its `meta/`-prefixed rows matching the bare model id like any prefixed key (`muse-spark-1.3`, the `-contributor` variants, `muse-wonder-1.0`). `muse-wonder-full-1.0` reads as unpriced on purpose: Meta sells Wonder Full only through Muse Code subscriptions and publishes no per-token price, LiteLLM and models.dev have no row for it, and on-n-off does not borrow Wonder 1.0's rate. **verified** (2026-10-16): Meta's Muse Wonder announcement, LiteLLM main and models.dev, and real sessions carrying both `muse-spark-1.3` and `muse-wonder-full-1.0`. Parser v3. **verified** (2026-10, real sessions): both line shapes, the cache-in-input arithmetic, and no line-id overlap between a parent and its subagents. Limits (`limits/muse.rs`, `limits/muse/mint.rs`): first the CLI's own key-mint call, the request it makes at startup and for `/usage`: `POST https://api.meta.ai/muse-code/key` with the stored device login (`Authorization: Bearer`, `X-Api-Version: 1.0.0`, body `{}`), whose answer carries `subs_tier_name` and `subs_usage { tier, window { used_percent, window_duration_mins, resets_at }, weekly { used_percent, resets_at } }` (reset stamps in unix **seconds**) beside the minted inference key, which is never parsed or kept. The token is read, never renewed, by `accounts/muse_store.rs`, which saved accounts also use to read and write whole logins: inline at `providers.meta.access_token` in config `auth.json` where the CLI stores it there; on macOS, where the CLI keeps it in its own Keychain item instead, from that item (`ai.meta.dev.credentials`, account `meta`) through `/usr/bin/security`. That item's value is a JSON bundle `{secret_schema_version, api_key, access_token}` with no refresh token (**verified** 2026-10-16, Muse 1.4.10); the read keeps only the parsed `access_token` and `api_key` (the API key for saved accounts, which store it in the encrypted vault), never writes or logs them, and treats a JSON object holding neither as no login. The lookup can prompt, and every Muse run rewrites `auth.json` and the item (the item keeps the key it mints), which leaves the item's partition list with Meta's team alone, so the first lookup after each run prompts again (**verified** 2026-11-20, Muse 1.4.24, on this machine: a `securityd` prompt for `/usr/bin/security` seconds after each `muse exec`, the item's `mdat` and `auth.json`'s modification time matching that run, and the `apple-tool:` partition approved minutes before gone). So the lookup's result, a denial or an unanswered prompt included, is reused in memory while `auth.json` names the same account (`user_email`, case-insensitive): Muse rewriting the same login asks nothing, while another account, or an item that was not found, reads the login again. A forced Limits read asks again too (the card's Try again or Check limits now, the shell's Refresh, the popover's or the notch's, and the read that follows an unarchive: each one a click asked for) when the result it would reuse is a failure or a refused token (`muse_store::ask_again`). A lookup that answered is never asked again that way. Every account operation the user asks for (a switch, a recovery, saving the current login) reads the login as it stands, since taking Muse's native lock or verifying its login forgets a kept answer; the Limits read and automatic remembering, whose save takes the observed lock instead, keep it, so a remembered login can lag behind a sign-in to the same account. The one read on-n-off makes by itself that asks again is for a token kept over a rewrite that the mint refuses (401, never an expired login, which Meta is not asked about): a sign-in to the same account may have replaced it, so the same Limits read forgets it and reads the login once more (`muse_store::record_refusal`). A token refused once read fresh is not read again over later rewrites, which would prompt after every Muse run while Meta refuses it; a forced Limits read asks again for it as for a failed lookup. A login past `providers.meta.expires_at`, read as epoch seconds when it is an integer, is not used, and the Keychain is not asked for it: the card fails asking to sign in with `muse` again. That unit is assumed from other readers of the file; a Keychain-stored login kept no `expires_at` in `auth.json` (**verified** 2026-10-19, Muse 1.4.10, on this machine); a value of another shape is ignored, and a wrong guess only sends a token that Meta then refuses, which fails the card. An API-key login (an `api_key` and no `access_token`, inline or in the item) holds no device token and reads unsupported, under the login's account, without a mint call; `META_API_KEY` is never a source. A `providers.meta` entry with no credential, or a Keychain item that is missing or holds neither secret, is no login: the card reads signed out, or asks to install Muse Code when no `muse` CLI is found. A Keychain lookup that fails, is refused or goes unanswered, an item that is not a JSON object, or, off macOS, a login `auth.json` says is kept outside it (which on-n-off cannot reach there) fails the card under the login's account; since the answer is reused, the card says on-n-off reads the login again when asked to check limits, when Muse signs in to another account or after on-n-off restarts. An inactive subscription or one needing payment reads unsupported on the signed-in card and fails a saved one, in the same words either way, under the login's account. Every other mint miss fails the card under its account, signed-in or saved, in the read outcome's words (`limits/outcome.rs`): a rejected token (401), like an expired login, reads "Muse's login has ended. Sign in with `muse` again to see subscription limits." on the signed-in card (failed, never signed out); a rate limit reads "Meta is limiting how often Muse usage can be read. on-n-off will read it again later." and holds the next read of that login until its `Retry-After`, signed-in or saved; a network, status or parse failure reads "The Muse usage read failed (<cause>). on-n-off will read it again later."; and an answer whose `subs_usage` has no readable window reads "Muse Code reported no usage.". The Limits read never starts Muse. An earlier fallback to `muse serve` was removed for two reasons. It raised Keychain prompts (**verified** 2026-10-19, Muse 1.4.10, on this machine, from the `securityd` log and Muse's own startup trace): `muse serve` reads Muse's Keychain item itself, and after an activation wrote that item through `/usr/bin/security` its partition list held only `apple-tool:`, so the Meta-signed binary (team `V9WTTPBFK9`) raised a prompt from a background refresh, once right after the Mac woke with no network. And it never gave usage: its MSP `usage/read` reports only usage that host observed from a provider frame, so a fresh `muse serve` answers `{}` until it completes a model turn; the observation is in memory only, and no other MSP method, CLI or attach path fetches it (**verified** 2026-10, Muse 1.4.8 and 1.4.9, including the completed-turn probe). on-n-off never spends a turn, and serve's `account/read` gave nothing the login file does not say. An answer for an active subscription (`is_subs_active: true`) with no `subs_usage` at all is a rolling window that has not started, since Meta omits the block while that window is idle: the card reads Ok with the plan and an unused 5-hour window (0%, no reset time, "Starts with your first message" as on Claude's card) and keeps the weekly it last read. The limits monitor counts a window as reset when its saved reset time has passed by the new reading and its usage dropped, so that idle reading sends the reset notice and re-arms the limit-reached one, as it does for Claude's idle 5-hour window. **verified** (2026-10-18, Muse 1.4.10, on this machine): a 5-hour window idle for over a day answered `is_subs_active: true` and `subs_tier_name` with no `subs_usage`; before v0.35.2, the read fell through to `muse serve` and the card failed saying Muse had not observed usage. Each Limits read asks the mint once, or twice when Meta refused a token kept over Muse's rewrite (below); how often Limits reads is `limits_refresh.rs`'s. **code** (2026-10, the same call in aiquokka, onWatch and quota-axi, including the Keychain service and account); **verified** (2026-10-16, Muse 1.4.10, a throwaway login): the answer carries `user_email`, which saved reads compare with the login's email (case-insensitive). **verified** (2026-10-16, Muse 1.4.9 on this machine): the endpoint answers an invalid token `401 {"title":"Authentication Error"}`, the Keychain item is present under that service and account, and with the prompt approved the mint read returned the live subscription ("Muse Code Power Usage", both windows populated) with no model turn spent. A mint reading and every failed read name the account by one rule, so no read moves the card to another account: the login's `providers.meta.user_email`, or the default account when it has none, even when the token is expired or the Keychain lookup was denied. The account id is the scoped `profile:` key of the lowercased email when the name is an email, with `email:<lowercased name>` kept as its legacy id, else the default account. The mint read opens the Muse device login only to make the CLI's own call with it: the token, held as `model::AccessToken`, never enters a DTO, snapshot, backup or log, and nothing is persisted but the card's figures; Muse logins can be saved, switched and signed out like Claude's and Codex's (`accounts/muse.rs`; see the accounts guide for the native store and the file-backed homes), so the Muse column has the same account controls; a saved Muse login is never renewed by on-n-off and asks for Sign in again once its token stops working. The read joins the shared Limits cache (`limits:muse`), the monitor's watched providers, the tray popover (its sections follow the providers the hook returns) and the side notch rail like the other two. |
| Live sessions | One folder a session, data `sessions/YYYY/MM/DD/<id>/session.jsonl`, named by its id, its dir dated by the session's local start date. The registry, data `runtime/muse/sessions/<id>.json` written by the running host, marks a session live whatever its age: `session_id` (else the file name), `session_name` and `workspace_label`, blank values ignored, a file over 64 KiB or whose fields are not strings skipped. The name and project are the registry's when it has them; otherwise the workspace is the value in the first head line naming `workspace_root` or `cwd` (`workspace_root` first within a line), at any depth. The names Muse itself claims live in SQLite stores on-n-off does not open. A turn's markers are a line's `payload.event.kind`: `model_response_created` / `model_input_trace_recorded` (start), `model_completed` / `assistant_message_committed` / `terminal` (end). Place is always Terminal. Read-only; read by the dated rollout reader shared with Codex (`side_notch/sessions/rollouts.rs`), whose walk, cap, tail and working rule are in [side-notch.md](docs/architecture/side-notch.md#live-sessions); feeds the side notch popover. |
| Togglable | plugins and skills (via CLI); MCP read-only |

## When adding a provider

1. Add the `AgentId` variant and its row in the provider catalogue (`provider_catalogue.rs`):
   the variant does not compile until `AgentId::facts` has a row, and
   `every_declared_provider_is_in_the_catalogue_once` fails until it is in `AgentId::ALL`, whose
   position is its tab. The row states its key (the serde name settings, snapshots and the UI
   use), display name, CLI binary and any binary aliases, whether it has a Limits reader (which
   also puts it on a fresh notch) and, if so, its Limits facts (`LimitsFacts`, started from
   `LimitsFacts::named(client, vendor)`, which a compile-time check requires to name both), which
   `UsageProvider` reads its transcripts (if any) and
   whether it offers saved accounts. Insert it into `RAIL_ORDER`, the side notch's order, which
   does not compile until it names every provider. Every Rust provider list is drawn from these;
   extend the catalogue's table test with the row, and copy the document
   `the_catalogue_the_ui_derives_its_providers_from_is_the_one_rust_keeps` prints into
   `src-tauri/src/provider_catalogue/fixtures/providers.json`.
2. Home in `paths.rs`. Adapter behind `AgentAdapter`; resolve the CLI via
   `cli_locate::resolve_provider_cli`. A fact the row turns on needs its behaviour too, where
   the compiler already asks for an arm: a Limits reader (`limits::limits_reader`, its read
   lock, `limits_refresh::cache_for`), a `UsageProvider` variant with its transcript format
   (`usage/transcripts/<key>.rs`: its directories, line markers, per-file parse and copy-group
   key, which the `format_of` match in `usage/transcripts.rs` asks for), an `accounts::Adapter`.
   The adapter declares its `capabilities()` (Capabilities, above); add it to the test adapters
   (`adapter::scratch_adapter`) and copy the document
   `the_agents_the_ui_builds_from_are_the_ones_each_adapter_describes` prints into
   `src-tauri/src/capabilities/fixtures/agents.json`. The agreement tests over `AgentId::ALL` fail
   while a fact and its behaviour disagree.
3. The UI keeps no provider list of its own: `ui/src/lib/providers.ts` derives its tabs, orders,
   names, commands and which screens a provider has from that fixture. Add the `AgentId` member
   (`ui/src/lib/types.ts`), which `providersContract.test.ts` holds equal to the fixture's keys, then
   the rows `tsc` asks for: the provider's colours and display paths in `providers.ts`,
   its icon in `ProviderIcon.tsx`, and, for a provider with Limits or saved accounts, the records
   keyed by `LimitsProvider` or `AccountProvider`, which the fixture's `withLimits` and
   `withSavedAccounts` widen to it; its card features come from the fixture's `limitsFeatures` row. The notch helper still keeps its own list, Swift's `ProviderId`
   (`src-tauri/macos/SideNotch/Sources/NotchCore/Models.swift`).
4. Every change through the change path: the adapter's `step` (argv or a document edit, and the
   files it touches), never a lock, check, backup or answer of its own; add its rows to
   `change/tests.rs`, and a regression test with a temp home (`paths::scratch_dir`) before the change.
5. Document the layout here, and mark what is verified vs assumed.
6. For the side notch: give it its slot in `RAIL_ORDER` (step 1), which alone sets the rail's
   order. The macOS helper needs a `ProviderId` case, a mark, an ink and a name, but no
   case-order edit: it draws the cells in the order the host sends them, and skips a provider it
   does not know.

Subscription dates share a per-account UI cache that account changes invalidate. The read is local: the
ID token of the signed-in login or of the saved profile, decoded in process, with no request of its own.

Claude plan labels come from the `oauthAccount` record every Claude usage read already checks
(`limits/claude_config.rs`, mapped by `limits/plan.rs`): `organizationType` names the subscription as `claude_<type>`, and
`claude_max` at `organizationRateLimitTier=default_claude_max_5x` displays **Max ×5**, at
`default_claude_max_20x` **Max ×20**. Missing or unknown tiers keep **Max**; other subscription
types keep their own label. This requires no request of its own.
The selected account uses the existing green status dot beside the main usage-window label
(or in the card header when usage is unavailable).

A Claude card shows no subscription status, term or renewal date, and offers Archive account only
from its menu, never in place of Use account. Claude Code's usage report carries none of them, and
on-n-off asks Anthropic for nothing beside it. Until 2026-09-29 a status badge showed
`organization.subscription_status` from the profile read on-n-off then made itself; on the user's
decision (2026-09-29) the badge went with that read rather than keep a profile call. A remembered
reading written with a `subscriptionStatus` still loads, the field ignored. No renewal or expiry date
was available to the Claude Code OAuth token either: the profile carried only `subscription_status`
and `subscription_created_at`, and the billing page's own `subscription_details` read answered that
token with 404 on `/api/oauth/organizations/{org}/…` and 403 on `/api/organizations/{org}/…`.
**verified** (2026-09-24, one Max account, read-only probe); **code** (Claude Code 2.1.282's profile
mapper reads no renewal, expiry or cancellation field).

A saved Claude account's card does say when its sign-in ends. Anthropic ends every Claude sign-in at a
fixed date that renewing never moves, and Claude Code keeps that date beside the tokens as
`refreshTokenExpiresAt`: Anthropic's `refresh_token_expires_in` at each renewal, or 30 days from
sign-in when Anthropic gives none. From 2.1.318 it also reports the date, as `loginExpiresAt` in
`claude auth status --json` and `credential_expires_at` on a `claude -p` JSON result: the stored
date, or null when no claude.ai login with a refresh token is stored, no usable date is stored, or
the access token outlives the date by more than three days. **code** (2.1.322); **verified** (2026-11-10, one Max account:
`loginExpiresAt` beside `authMethod` `claude.ai`). Once the date passes, Claude Code's next renewal is refused, it
empties the login but keeps the date, and every session answers "Login expired · Please run /login".
Claude Code's own notice ("Your login expires in N days") appears only in its terminal and only for
the signed-in login in its last three days, so a saved account in its home never shows it. Through
the last seven days the card's header carries **Sign-in ends <date>** in the subscription badge's
amber style, filling as the date nears; once it has passed, a red **Sign-in ended**, the message
"Claude ended this sign-in on <date>. Sign in again to use this account." in place of any other,
and **Sign in again** as the card's button instead of Use account. Hover or focus shows the exact
device-local time. The date reaches the card as the profile's login state (`ending` or `ended` with
its date, `loginState`; see Login state in `docs/architecture/accounts.md`) through the account
listing (`accounts::list`), which reads it from the default store and from each saved account's own
login (in the vault or its home), credited to the account that login's `oauthAccount` names. For a
Claude Code store the listing asks Claude Code first (`loginExpiresAt`) and keeps the stored date
for when it gives no answer for that login (Homes in `docs/architecture/accounts.md`). The
card reads only that state, never a per-provider switch, so a provider whose adapter reported a
sign-in deadline would get the same tag, with its own name in the copy. A sign-in still awaiting Use account is
newer than whatever the default store holds for that account, so it reads only its own login;
otherwise the default store's date comes first. The listing reads the credential document
for that date only when Claude Code gives no answer for that login: it uses no token and sends
nothing. A saved account in its home has the date
its profile records whenever on-n-off holds the login (a save, the move into or out of the home,
a home taken back), so the listing reads no home's Keychain item for it; a profile an older
version wrote is read once and the date recorded. A login replaced in its home outside on-n-off
keeps the recorded date until on-n-off next holds it. The signed-in account shows its date even
with no saved login, and its card never reads as refused or another account. **code** (Claude
Code 2.1.296): the field, the 30-day default, the emptied login keeping the date, and the three-day
notice. **verified** (2026-10-12): a login renewed that morning kept its date three days out, and a
login 31 days past its `/login` was refused at its next renewal.

The Codex plan badge follows CodexBar's plan-code mapping (`limits/plan.rs`): `pro` displays **Pro ×20**,
and `prolite` (including separator variants) displays **Pro ×5**. Other providers keep their
own plan names. The subscription badge to the left of the plan shows the term: a plan that renews is **Auto-renew**, one
that will not is **No renewal**, filling with subtly textured amber through its last seven days and red
with white text once the recorded end has passed, so the plan to spend down first stands out. An elapsed
renewal is **Unconfirmed**. Hover or keyboard focus shows the exact device-local date and clock time,
the days remaining, the note (cancelled, a scheduled plan change, a payment overdue) and when the term
was checked. A card the endpoint never answered for shows **Until <date>** from the login's ID token,
with the caveat that the token does not say whether the plan renews, and drops the badge once that date
passes. A local minute timer updates the presentation; the badges make no requests of their own.

## Saved subscription profiles

Limits and Settings expose explicit account controls for Claude, Codex and Muse through `AgentAdapter`
capability checks. Behind that gate, everything the account controls do differently per provider
lives in the provider's accounts adapter, `accounts/claude.rs`, `accounts/codex.rs` or `accounts/muse.rs`: which native
store the environment selects and when account changes defer to the official client, the CLI's
sign-in, sign-out and verification commands and their environment, the read and write of its login,
an isolated sign-in and its cleanup, which running processes are its clients, and how a saved
login is read (identity, email, credential generation, renewal). Save current, add, sign in again,
use, rename, remove, and sign out are separate operations. Add uses official CLI sign-in in an isolated home. Before saving, it attempts a first
usage/plan read through the same provider readers, then rereads the resulting credential generation.
Only the exact provider/user/workspace observation is persisted after successful profile publication.
Usage failure does not discard sign-in or old history. A fresh scoped observation hides only its
matching legacy card; it never imports old unscoped quotas, except Muse's (below). Use changes the default native CLI
login after preserving its latest credential; it does not call logout. Native readback decides
which profile is active. A new sign-in for an already active identity is shown as ready to use.

Limits and the tray popover order one provider's cards the same way: the active login first; then
every account with usage left, the most usable capacity first, where the reading's `planCapacity`
weighs the percentage its fuller main window has left (a Max ×20 at 30% outranks an untouched Max ×5);
then the accounts that are out of usage, the one whose last full window resets soonest first;
accounts with no usage known last. Usage left always outranks waiting for a reset, and equal
ranks keep the backend's order, newest observation first. The rule lives in the card model both
surfaces render, `ui/src/features/limits/limitCards.ts`, on the shared `usageLeft` /
`usableAgainAt` helpers and the capacity Rust reports (Plans, above); the backend itself still hands accounts over newest
first.

Native Codex file, keyring, and auto storage are handled explicitly. Ephemeral or alternate
credential backends, selected Codex configuration profiles, custom native homes (a Claude home
chosen by `CLAUDE_CONFIG_DIR`, or a store `CLAUDE_SECURESTORAGE_CONFIG_DIR` moved), environment auth
and detected forced-login policies are refused with guidance to use the official CLI. Claude's
isolated login uses the custom-home Keychain namespace on macOS; activation preserves shared MCP
OAuth and all unrelated configuration fields. Ordinary Claude activation allows running clients,
relying on Claude Code's native credential-change handling while retaining native refresh locks
(plus the config file's lock and, around the credential write, `.storage-write.lock`), the
protected journal and identity readback. Verification runs only after those locks are released.
Claude's verification is local (`ClaudeNative::verify`): it reads and identifies the published login,
runs `claude auth status --json`, which reads only what is stored and asks Anthropic nothing, and
requires `loggedIn: true`, the login's organization as `orgId` and, when the login names an email,
that email as `email`; then it reads the store again and requires the same login. It never renews:
an expired incoming login is accepted and Claude Code renews it on its next run, and a login
Anthropic refuses shows as a failed read at the next Limits poll. A local check rather than a
`/usage` run is the user's decision (2026-09-29). Codex activation still requires closed clients.
Sign-out and explicit crash recovery require closed clients for both providers. Existing IDE
sessions are not promised immediate adoption, and Claude Desktop never adopts a switch (Desktop
account, above).

Saved credentials and interrupted-switch recovery live in an encrypted vault under
`~/.on-n-off/accounts/`; the vault key is in macOS Keychain or Windows Credential Manager. No
plaintext fallback exists for the vault. Active native credentials are authoritative, and inactive
profiles are not independently renewed by on-n-off after native activation. A saved Claude account
that is not the signed-in one keeps its login in its own home, a persistent Claude config dir under
`~/.on-n-off/accounts/homes/` (`accounts/homes.rs`, `accounts/claude/home.rs`; see the Homes
section of `docs/architecture/accounts.md`): the scoped Keychain entry `Claude Code-credentials-<hash
of that dir>` on macOS, created by on-n-off's first write there through `/usr/bin/security`, and the
home's `.credentials.json` on Windows, as Claude Code keeps any login there. The home records its
provider in `provider.json`; one from before that record is Claude's when it holds a `.claude`
config dir and no Muse `config/muse` dir, and only Claude's own reads tear it down, its Keychain
entry first (Owners, in the Homes section). Before every read of
saved accounts, such a login moves from the vault into its home; a switch moves it back out, and
empties the home, before publishing it. Its usage is Claude Code's own report in the home
(`limits/claude_cli.rs`, the Usage / Limits row above), and Claude Code renews the login there itself,
so on-n-off sends no Claude grant for a saved account. When Claude Code reports nothing, its `claude auth status --json`
in the home tells a home signed out of its login (`loggedIn: false`, the card asking for a new
sign-in) from a report that could not be had. A Claude login still in the vault, one whose move
failed, is never sent: its read fails with "This account's login has not moved into its home yet; the
next read tries again.", and the next read tries the move again. **verified** (2026-09-29, Claude Code 2.1.284, throwaway sign-ins):
Claude Code reads a home on-n-off built (only `oauthAccount` in `.claude.json`, the login filed by
`security`) with no onboarding, and a home emptied to Claude Code's signed-out shape answers with no
report. Claude Code's own logout deletes the home's Keychain entry; whether it also ends the
account's other logins is unproven, so removing a home never logs out. Saved-account usage polling
reads Codex with access tokens through its Limits reader, which the accounts adapter dispatches
(`Adapter::read_usage`); only never-activated isolated Codex sign-ins own automatic vault renewal
(`Adapter::renews_privately`). Saved Codex profiles use the account-scoped ChatGPT
usage endpoint (`wham/usage`, read beside app-server's parser in `limits/codex.rs`) separately from
the native app-server reader, which is never started for a saved profile; a body without an
`account_id` is accepted. A login that now signs in as a different account renews nothing and waits
for a new login: "This saved login now signs in as a different account. Sign in again." A rate-limited
saved read waits at least its `Retry-After`. A saved card reads every failure in the read outcome's
words (`limits/outcome.rs`): a vault login refused reads "Usage refresh needs sign-in again or
renewal by the client that owns this login." and waits for a new login; an account home signed out
of its login or refused reads "This account's saved login has ended. Sign in again."; a rate limit,
a network or status failure and an answer with nothing observed read as on the signed-in card,
naming the cause, where they once read "Usage refresh is rate limited." or "Usage refresh is
unavailable." without it. A refused login, in the vault or in its home, and one that now signs in
as another account wait for a new login: the poll keeps the generation it read (the vault login's
fingerprint, or the home's id and its login stamp: the attributes of a Claude home's Keychain item,
never its secret, and the metadata of its `.credentials.json` or a Muse home's `auth.json`, never
their contents) and reads it again only
once that changes. The profile's login state says so (`refused` or `otherAccount`), and every
provider's card then reads "<Provider> no longer accepts this saved login. Sign in again to use
this account." or "This saved login now signs in as a different <Provider> account. Sign in again to
use this account.", tags itself **Sign-in refused** or **Other account**, and offers **Sign in
again** as its button, with Use account kept in its ⋯ menu. Until 2026-10-20 only a Claude sign-in
past its date changed the card: a refused Codex or Muse login, or a Claude home refused before its
date, still offered Use account with the reason in the usage clock's tooltip, and a login refused
in its home was read again on the backoff. Every card a saved poll produces is marked
`savedProfile`, so a card's read standing calls a reading remembered only when it is neither the
signed-in account's nor a polled saved profile's. The first usage after a sign-in is read in the isolated
home by the provider's own client: Codex's app-server, and for Claude the report the signed-in card
reads (the Usage / Limits row above), `claude -p /usage --safe-mode` with the same arguments and
environment and `CLAUDE_CONFIG_DIR` set to that home (`limits/claude_cli.rs`). A saved account's home
and a sign-in's alike must name the expected user and organization in their `.claude.json`
`oauthAccount` before Claude Code starts and after it answers, and the plan comes from that record.
Any other missing report, a failed exit or no answer within 90 seconds reads as unavailable, never as
a refused login.
Native and saved reads order limit windows consistently: weekly, then session, then per-model.
Renewal uses an encrypted intent/reply journal and blocks activation after an ambiguous outcome. Sign-out can revoke all saved workspace logins for that user; removal
only removes on-n-off's saved copy. Abandoned isolated-login directories are cleaned only after
their lease is free and provider processes are gone.

New observation keys include both user and workspace/organization. Older snapshots still load as
historical observations and are not assigned to an inferred workspace. A scoped card that does not
stand unavailable (its read answered, or it still shows what an earlier read recorded) folds the old
card into its own in the Limits read's column (`limits::column`) when both its legacy provider ID and
email (trimmed, ASCII case ignored) match, the same for the Limits screen and the tray popover; the
account guide owns the rule. This survives cache reloads without transferring unscoped usage; other users and
workspaces remain separate. Muse is
the exception: its legacy id, `email:` and the lowercased email, names the whole identity, so a
Muse card's first successful scoped reading takes the weekly window its legacy card last read when
the reading has none of its own, and the legacy card is then superseded. Remove account
removes the selected card and the superseded legacy cache its column entry folded in. Unattributed Codex session
events cannot update a profile-scoped saved observation.

See [accounts architecture and validation boundaries](docs/architecture/accounts.md).

Saved profile names use the provider email. An optional free-text category belongs to each
account (provider and card account id), saved or not, for every provider, and survives credential
updates. “Remember accounts on this device” is an explicit global opt-in for Claude, Codex and Muse,
checked about every 30 seconds while the app runs.
Disabling retains saved profiles; removing one excludes it from automatic reenrollment until an
explicit Save current or Add account. Background discovery never activates a profile.

Subscription dates appear directly on Limits cards, for the signed-in login and for saved inactive Codex
accounts alike, read from each login's own token without activating or refreshing the CLI login. Cached
legacy cards without a native or saved identity are display-only.

### Account Keychain access on macOS

Account reads use `/usr/bin/security` (`accounts/keychain.rs`), and find Claude Code's item under
Claude Code's own account name first, then under the account a service-only lookup names (the
Account store row above). Limits' own Claude read opens no Keychain item: Claude Code reads its
login itself. The account list and saved-account polls do read the native store, to tell the
signed-in account apart. Each native verification still rereads the credential; no native login is cached
for this purpose. Account writes go through the same tool: activation publishes a login with
`security add-generic-password -U`, and removing an isolated sign-in's scoped entry uses
`security delete-generic-password`. The app never opens a provider's item with its own Keychain
identity, which is ad-hoc signed and so changes with every build: an item the app had written
itself asked the user again on the next `security` read, and again after each update. The vault
key is the one item the app opens itself. The account vault's encryption key is unlocked once per storage root and app
session, in memory only. Concurrent account and subscription reads share the pending unlock. A denied
unlock is retained for background reads; an explicit account operation can retry it. Existing
vaults unlock before taking the shared storage lease, so an authorization prompt cannot cause
Codex account-lock timeouts. Initial vault/key creation remains serialized, and encrypted writes
and identity rechecks keep their existing leases.

A failed account-list unlock exposes a Retry action beside the error. It unlocks the existing
vault and reloads accounts; it does not start sign-in, create a vault, or change a CLI login.
