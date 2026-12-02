# Prerelease smoke test (Windows and macOS)

Early prerelease build of **on-n-off**: desktop switchboard for Claude / Codex / Antigravity / Cursor / Muse plugins, skills, MCP, accounts, limits, and local usage estimates.

The Windows notes come first; macOS-specific notes are in [macOS](#macos) below. The smoke order and safety notes apply to both.

## What you get

- Windows installer: `on-n-off_<version>_x64-setup.exe` (NSIS)
- Not Authenticode-signed → Windows SmartScreen may warn; choose “More info” → “Run anyway” if you trust the sender
- Stable releases include mandatory Tauri updater signatures for in-app update integrity

## Prerequisites (Windows, not WSL)

1. **WebView2** — usually already on Windows 10/11
2. Agent CLIs on the **Windows** PATH (so the app can see them):
   - `claude`
   - `codex`
   - `agy` (Antigravity; optional)
   - `muse` (Muse; optional)
   - `gh` (GitHub CLI, signed in with `gh auth login`; optional, needed only by **Pull requests**)
3. Optional: Node/`npx` if you will install skills via `npx skills add …`

On Windows the app reads `%USERPROFILE%\.claude`, `.codex`, `.gemini`, `.cursor`, and `.on-n-off`, plus Muse's `%APPDATA%\muse` and `%LOCALAPPDATA%\muse`.  
CLIs or transcripts that exist **only inside WSL** will look missing unless the same tools/data also exist on the Windows side.

If a CLI works in a terminal but the app says **os error 193** / “not a valid Win32 application”, open **Settings**, click **Diagnose**, and point **Binary** at the `.cmd` or `.exe` next to the nvm/npm shim (the extensionless `claude` file is not a Windows program).

## Install & run

1. Run the setup exe
2. Launch **on-n-off**
3. Confirm agent tabs show CLI status (green = found on PATH)
4. Open **Settings → Application updates** and confirm the installed version and installer format are correct

## Suggested smoke order

1. **Overview / Plugins / Skills / MCP** — browse only first
2. **Usage** — scan local transcripts (read-only of agent files; may write caches under `%USERPROFILE%\.on-n-off\`)
3. **Limits** — live Claude subscription limits from Claude Code's own usage report (`claude -p /usage --safe-mode`, which starts none of your hooks, plugins or MCP servers and needs a Claude Code from June 2026 or later; an older one shows **Update Claude Code**), plus Codex subscription limits through `codex app-server`. Claude Code and Codex each own their login and its renewal; on-n-off sends no Claude token. The opt-in saved-account manager can preserve verified logins and activate a chosen profile. For account-switch smoke tests, use designated throwaway accounts with provider clients closed; ordinary navigation is read-only. On macOS, click **Allow** on the one-time Keychain prompt for `security`, which the account controls raise when they read Claude Code's login. Remembers each account's last numbers under `%USERPROFILE%\.on-n-off\limits\` so switching accounts with `codex login` / `claude` keeps the other one listed; **Remove account** on a card that is not signed in deletes that file, the legacy history folded into the card and its saved login, if it has one. Optional limit notifications are off by default under **Settings → Limit notifications**. When enabled, the background monitor checks every 5, 10, 15, or 30 minutes while the app is running, notifies once, with the default system sound, when a window reaches 100% or resets, backs off after provider failures, and stores its deduplication baseline in `%USERPROFILE%\.on-n-off\limits-monitor.json`.
4. **Pull requests** — your open GitHub pull requests (review requested, authored within the configured scope, assigned) with each one's CI rollup and merge state: an Approved / Changes requested badge from the review decision, and one merge badge — Conflicts, Queued (#position) for the merge queue, Auto-merge, Ready to merge, Behind base, or Blocked when nothing on the row already explains it (it stays quiet while a review is still required, since that is every protected PR's default state, and when changes were requested or CI is not green). Mine also lists a pull request someone else opened once it carries a non-merge commit you wrote, tagged "by @author"; it is found from your recent pushes, so it appears only after you push to its branch, and never for a branch that is its repository's default branch. Rows are grouped by repository: a list that spans several repositories gets one sub-heading per `owner/name`, a list from one repository names it on its title row instead, and either way the row itself carries only author and branches. The dot opens the checks tab, the row opens the PR. The row badges' vertical nudge was tuned against SF Mono; on Windows (Cascadia Mono / Consolas) check that the badge capitals sit centred on the title. Needs the GitHub CLI installed and signed in (`gh auth login`): on-n-off runs `gh auth token` once per app run and, on each refresh, sends one GraphQL request for the lists (and, when GitHub does not answer it in time, five more at once, one per list search), reads your recent pushes from the events API at most once a minute, sends one more GraphQL request when you have pushed branches or found pull requests to look up, and a third when a found pull request's head moved, all to `api.github.com`; it never writes to GitHub. The branches and pull requests found this way are kept under `%USERPROFILE%\.on-n-off\github\contributions.json`. The last good read is kept under `%USERPROFILE%\.on-n-off\github\prs.json` and shown with an amber strip when a refresh fails. **Settings → Pull requests** holds the scope (`org:NAME`, `user:NAME`, `OWNER/REPO`), the refresh interval (30 s to 5 min; the screen polls only while the window is visible, the monitor polls on the same interval whenever notifications are on), and the opt-in notifications for the Mine PRs the screen lists, contributed ones included — CI failed / passed / green again, approved, changes requested, merge conflicts appeared or cleared, ready to merge (which speaks for the good news arriving with it), and merged — whose baseline lives in `%USERPROFILE%\.on-n-off\github\monitor.json`. Every notification plays a system sound: going green with no conflicts plays one (Glass on macOS, the IM toast sound on Windows), a merge plays another (Hero / Mail), everything else the platform default; the OS's per-app sound switch silences them all. On macOS the bundled app posts through UserNotifications and re-asks for alert + sound permission at startup while a notify setting is on, which is what makes the "Play sound for notifications" switch appear under System Settings → Notifications → on-n-off; check it is on when a notification arrives silently. Within each list, rows that need fixing (failing CI, conflicts, changes requested) come first, then rows that are waiting (pending CI, behind base, blocked for no visible reason), then the rest, newest activity first.
5. **Side notch** (Windows 11 only; the settings card says so on older builds) — see below
6. **Agent config** — check paths and project scope
7. Only then try a **single toggle** or install on a throwaway plugin if you want write coverage

### Side notch on Windows

**Settings → Side notch**: choose a display, a size, an edge, and **Always show** or **Show
on hover**. There is no helper process and nothing to install — the app paints one
transparent always-on-top overlay window per display and presents it with
`UpdateLayeredWindow`. Things worth looking at, because they are where Windows differs:

- The rail reaches the screen edge with no drop shadow, hairline, or gap around it.
- Empty parts of the overlay click through to whatever is underneath; only the drawn rail
  and popover take the pointer.
- Reaching the collapsed pill with the pointer opens the rail, and leaving closes it.
- Text matches the app's own: same face, same weight, same crispness as the window beside
  it, with header marks level with their titles. Compare a popover against the Limits
  screen at the same zoom.
- At 125 % or 150 % display scaling the cells stay on whole pixels and nothing jumps when a
  popover opens above the rail's top edge.
- **Open Limits** / **Open Pull requests** show and raise the main window. Windows refuses a
  foreground change from a non-activating overlay, so a window that was already behind
  another app flashes in the taskbar instead of coming forward; that is expected.

## Safety notes

- File-patch toggles backup under `%USERPROFILE%\.on-n-off\backups` and roll back on write failure
- CLI-driven install/enable/uninstall backs up config first, but does **not** undo CLI side effects automatically
- `npx skills` installs are not backed up by on-n-off
- Prefer not to run “master cut” (off by default) on a real machine

## From source (alternative)

```bash
bun install
bun run test
bun run tauri dev
```

Needs Bun + Rust toolchain + WebView2.

Ordinary local release build (no signed updater artifacts):

```bash
bun run tauri build
```

The installer lands under `src-tauri/target/release/bundle/nsis/` (or your `CARGO_TARGET_DIR` if set).

The GitHub release workflow builds the NSIS installer with the production
updater configuration and signing secrets. The signing job runs in the `release`
environment, so a pushed tag waits for a manual approval before anything is
signed. Do not publish its draft until the installer, its `.sig` file,
`latest.json`, checksums, and attestations have been inspected.

## macOS

### What you get

- Disk image for Apple Silicon: `on-n-off_<version>_aarch64.dmg` (drag `on-n-off.app` to Applications)
- The app is ad-hoc signed and **not notarized** → Gatekeeper blocks the first launch. Right-click `on-n-off.app` → **Open**, or allow it under **System Settings → Privacy & Security**. Verify the SHA-256 checksum or GitHub attestation first.
- Stable releases ship a signed `on-n-off_<version>_aarch64.app.tar.gz` for in-app updates (`darwin-aarch64`)

### Prerequisites

1. macOS on Apple Silicon (Intel Macs are not built yet)
2. Agent CLIs installed any usual way (`claude` native installer, `npm`/`nvm`/`volta`/`bun` for `codex`, Homebrew…). Finder launches apps with a minimal `PATH`; the app asks your login shell (`$SHELL -i -l`) for its `PATH` once at startup and also checks well-known folders (`~/.local/bin`, `/opt/homebrew/bin`, `~/.nvm/versions/node/*/bin`, `~/.volta/bin`, `~/.bun/bin`, …). If a CLI still shows missing, run `which <cli>` in Terminal and paste that path into **Settings → Binary**.
3. Optional: Node/`npx` for `npx skills add …`, and the GitHub CLI (`brew install gh`, then `gh auth login`) for **Pull requests**. `gh auth token` reads `gh`'s own Keychain item, so no Keychain prompt appears for it.

The app reads `~/.claude`, `~/.codex`, `~/.gemini`, `~/.cursor`, `~/.on-n-off`, and Muse's `~/.config/muse` and `~/.local/share/muse`. From Claude Desktop's app data it reads `config.json` and the cached usage answer of each Claude account's organization, nothing else. Because it inspects project folders (for project-scoped MCP/skills and transcripts), macOS may ask for access to **Documents** or **Desktop** the first time; declining only hides those project-scoped entries.

### Side notch

**Settings → Side notch**: choose a display, pick **Always show** or **Show on hover**, and an edge. Expect the notch silhouette with one ring per provider, Claude's and Codex's leading with their weekly window (Claude's with Fable's inner ring, Codex's with a business member's workspace-credit share), and a pull-request cell whose ring is split per pull request by CI colour. Hover a cell for its popover (quota windows weekly first, as the Limits screen lists them, and live sessions; pull requests with a copy button that puts a linked "review please: <title>" on the clipboard, paste it into Slack to check the link survives). Click pins the popover, Escape releases it. Top and bottom lay the cells side by side. On macOS the helper is bundled under `Contents/Helpers/on-n-off-notch.app`; nothing here writes to GitHub or provider homes.

### From source on macOS

```sh
# once: install Xcode from the App Store; the notch helper needs full Xcode (OS.md)
curl https://sh.rustup.rs -sSf | sh   # once
bun install
bun run test
bun run tauri dev
bun run tauri build --bundles app,dmg   # .app + .dmg under src-tauri/target/release/bundle/
```

The `.dmg` step styles the Finder window through AppleScript, so a local build needs Automation permission for your terminal (System Settings → Privacy & Security → Automation → Finder). Without it the `.app` is still produced under `src-tauri/target/release/bundle/macos/`; the release workflow builds the `.dmg` on GitHub's macOS runners.

## Out of scope for this smoke

- WSL-only agent installs
- Signed/notarized installers (Windows Authenticode, Apple notarization)
- Intel (x86_64) macOS builds
- Project-level write/disable
- Antigravity usage transcripts
- Codex subscription terms come from ChatGPT's billing endpoint, with the login token's date as the fallback (Usage is an API-equivalent estimate; Limits shows the vendors' own percentages)

The product is still taking shape. Open a GitHub issue with reproducible steps if anything breaks on your system. Do not include agent transcripts, credentials, or private configuration in an issue.
