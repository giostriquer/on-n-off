# OS.md — platform differences that bite this app

Working notes on Windows vs macOS (and Linux where it applies). Everything here was hit in
practice while building on-n-off; keep it factual and add the date or PR when you learn something new.

## Where a GUI app's PATH comes from

| | Windows | macOS |
|---|---|---|
| Launched from a terminal | inherits the terminal's PATH | inherits the terminal's PATH |
| Launched from the shell/Finder | the PATH the parent (Explorer) had **when it started**; installers that append to the registry PATH are invisible until Explorer or the machine restarts | a **minimal** PATH (`/usr/bin:/bin:/usr/sbin:/sbin`); nothing from `~/.zshrc`, so nvm/volta/homebrew shims are invisible |
| Fix in `cli_locate.rs` | second tier = the registered user + machine PATH from `HKCU\Environment` and `HKLM\...\Session Manager\Environment` (`%VAR%` expanded, HKLM values are `REG_EXPAND_SZ`) | second tier = `$SHELL -i -l -c` probed once, off the UI thread, 5 s cap |
| Third tier | `~/.local/bin`, `%APPDATA%\npm`, `%LOCALAPPDATA%\Volta\bin`, `%LOCALAPPDATA%\agy\bin`, `%LOCALAPPDATA%\cursor-agent`, `%LOCALAPPDATA%\Programs\GitHub CLI`, `%ProgramFiles%\GitHub CLI`, `C:\nvm4w\nodejs` | `~/.local/bin`, `/opt/homebrew/bin`, `/usr/local/bin`, nvm versions (newest first), volta, bun, npm-global, fnm, pnpm |

Spawned CLIs get the merged list as their `PATH` so `#!/usr/bin/env node` shims work.

The GitHub CLI (`gh`, used by the Pull requests screen) is found the same way; its Windows roots are the MSI / machine-scope winget folder under `%ProgramFiles%` and the user-scope winget folder under `%LOCALAPPDATA%\Programs` (added 2026-08 with the Pull requests screen). On macOS `gh auth token` reads `gh`'s own Keychain item; **observed** (2026-08, release `.app` launched with `open`): the read completes without a Keychain prompt for on-n-off, presumably because the item's ACL names `gh`'s helper rather than the calling app.

## Launchers and executables

- Windows: npm/nvm shims are extensionless files that Windows cannot spawn (os error 193). Prefer the
  `.cmd` / `.exe` next to them (`PATHEXT`, default `.EXE;.CMD;.BAT;.COM`). `launchable()` returns the
  file with PATHEXT's casing (`agent.CMD`), so compare launcher paths case-insensitively in tests.
- Unix: a candidate must carry the executable bit; a symlink counts (`fs::canonicalize` to see where
  it really lives — Cursor's `~/.local/bin/agent` resolves into `~/.local/share/cursor-agent/...`).
- Test doubles: `cli_stub.rs` writes a `.cmd` on Windows and an executable `sh` script elsewhere.
  Never hand-write batch files in tests.
- Child processes: drain stdout and stderr concurrently from spawn (`process.rs`); waiting for exit
  first deadlocks on full pipes on both platforms. A CLI kept running and spoken to over stdio in
  line-delimited JSON-RPC (`codex app-server`) goes through `json_line_session.rs`,
  which drains stderr from spawn, reads stdout one bounded line at a time within one deadline, and
  kills the child when the session is dropped.

## Filesystem

- Paths: no hard-coded drive letters or `\`; build with `Path::join`. Windows paths compare
  case-insensitively — dedupe with a lower-cased key on Windows only.
- `File::set_modified` on a **directory** handle fails on Windows (needs backup semantics). Order
  versioned folders by manifest content / file mtimes, not directory mtimes.
- Symlinks: creating them on Windows needs Developer Mode or admin, and Git checks a symlink out as a
  plain text file unless `core.symlinks=true`. Do not rely on repo symlinks (this is why `CLAUDE.md`
  is `@AGENTS.md`, not a link).
- Line endings: `.gitattributes` normalises to LF; `.ps1/.cmd/.bat` stay CRLF. Write files from
  scripts with explicit `\n`.
- Temp dirs: `%LOCALAPPDATA%\Temp` vs `/tmp`; use `paths::scratch_dir` in tests and clean up.

## Processes, ports, sandboxes

- Vite dev port `1420` is `strictPort`; a second app/worktree needs `--port` (Vite CLI flag beats
  config) plus a Tauri `--config` override of `build.devUrl` / `beforeDevCommand`.
- WebView2 (Windows) shares one browser process per user-data folder. Two on-n-off builds with the
  same identifier share it, so `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` (e.g.
  `--remote-debugging-port=9222`) only applies if you also set a private `WEBVIEW2_USER_DATA_FOLDER`.
  With that, the app can be driven over CDP for read-only QA.
- Restricted Windows sandboxes: Vite/esbuild can fail with `spawn EPERM`; rerun in an approved
  context, do not patch code around it.
- macOS: the built `.app` launched with `open` has the Finder PATH — test CLI resolution that way.
  Reading agent homes may prompt for Documents/Desktop access; the account controls on `Limits`
  trigger a one-time Keychain prompt for `/usr/bin/security` when they read Claude Code's login (the
  Claude usage read itself is `claude -p /usage` and opens no credential). Limit notifications use
  the native notification permission;
  the monitor detects sleep/wake from a wall-clock heartbeat because desktop Tauri does not emit
  `RunEvent::Resumed`.
- Windows: native notifications must be tested from an installed build; a development build can use
  PowerShell's app name and icon instead of on-n-off's identity.

The Windows library test executable links the same `resource.lib` that Tauri builds for the
application binary. Its manifest selects Common Controls v6, which the dialog plugin needs for
`TaskDialogIndirect`. Without it the Windows loader can exit before the first test runs.

## Packaging and updates

- Windows: NSIS only (`ON_N_OFF_INSTALLER_KIND=nsis` is a `rerun-if-env-changed` build input, so each
  installer kind is its own `tauri build` pass); unsigned → SmartScreen warning; verify SHA-256 / attestation.
- macOS: `.app` + `.dmg` (Apple Silicon), ad-hoc signed, not notarised → right-click → Open on first
  launch. The dmg step needs Automation permission for the terminal locally.
- Installers carry `THIRD_PARTY_LICENSES.md`, the license text of every Rust crate and JavaScript
  package they bundle. `scripts/third-party-licenses.mjs` writes it: `cargo about generate` over
  the two shipped targets (`src-tauri/about.toml`, the same targets as `deny.toml`; build and dev
  dependencies and the unpublished app crate left out), every production npm package reached from
  `package.json`'s `dependencies`, optional ones included (`@types/*` left out), and the build tools
  whose own code Vite emits into `ui/dist` (`BUILD_OUTPUT`: tailwindcss's preflight, Vite's preload
  helper, Rolldown's runtime). A license that `about.toml`'s `accepted` list does not name, an npm
  package without a `license` field or license text (unless `TEXT_FROM` maps it to one that has
  it), or a dependency that is not installed fails the run. `ci.yml`'s `frontend` job runs it on
  every pull request, so a dependency bump that trips one of those fails before it reaches main.
  `scripts/build-bundle.ps1` runs it before `tauri build`, adds the file through
  `src-tauri/tauri.licenses.conf.json`, and checks that the build carries a byte-identical copy:
  inside the `.app` for the dmg, and for NSIS next to the release binary, where tauri-build copies
  each resource of the merged config. The NSIS installer embeds the generated file itself, from the
  same merged config, so that copy proves the config reached the build. The bundle, release and frontend
  jobs install a pinned cargo-about (`scripts/install-cargo-about.ps1`, SHA-256 checked;
  `CARGO_ABOUT` overrides the binary the script runs). A plain local `bun run tauri build` leaves
  the file out.
- Bundle and Release launch the app they built before keeping it. `scripts/launch-smoke.ps1
  -InstallerKind nsis|dmg` starts `target/release/on-n-off.exe` or the `.app`'s binary from a scratch
  `ON_N_OFF_HOME` and fails if it exits within 20 s. Its `side-notch.json` turns the notch and every
  pull request list on and leaves the rest at their defaults, so every provider gets a cell. The
  WebView2 profile (`WEBVIEW2_USER_DATA_FOLDER`) and `gh`'s login (`GH_CONFIG_DIR`) live in the
  scratch home and `GH_TOKEN`/`GITHUB_TOKEN` are dropped, so a local run never uses a real login.
  The notifications in `settings.json` stay off: the GitHub monitor's first poll waits the whole
  20 s, and on macOS the limit alerts would ask for notification permission. On Windows the smoke
  also needs an `on-n-off Side notch` window from that process, so it keeps covering the in-process
  notch; `workflows.test.mjs` checks that name against `win_window.rs`. The smoke waits up to 90 s
  for that window (`-WindowSeconds`), then requires the app to stay up the 20 s from the moment it
  opened; a process that exits during either wait fails it, and it prints when the window opened.
  The notch and the tray open from the setup hook, which the first launch on a fresh runner
  reaches only after WebView2 starts cold: 6.9 s, 19.1 s and 27.2 s on three runners, and 0.5 s on
  every later launch (**verified** 2026-11-20, `windows-2025-vs2026` image 20261116.315.1). When
  one 20 s limit from launch covered both, the v0.40.1 release build failed the smoke twice while
  Bundle passed it on the same commit. v0.36.0 to v0.38.0 crashed
  at launch whenever the notch was on, and a crash that early also stops the in-app updater, whose
  check runs in the window after it loads: the only way out was the installer on the release page.
  The smoke fails that build with `0xC0000005` in about a second. On Windows, run it locally only
  while no other on-n-off is open, or against a `--no-default-features` build: single-instance hands
  a second copy over to the first, which exits and fails the smoke.
- `tauri-plugin-updater` is built without its default `zip` feature. A Windows update is the signed
  NSIS installer and a macOS one the `.app.tar.gz`, both of which the plugin installs without it,
  so the `zip` crate and its advisories stay out of the build. Turn it back on only for a zipped
  updater artifact.
- Icons: `icon.icns` carries macOS margins + drop shadow; Windows `icon.ico` / PNGs must be full-bleed
  with transparent corners (no shadow). Regenerate the Windows set from the icns master, not the
  other way round.
- Windows taskbar icon: Windows 11 draws a running window's taskbar button from the shell's cached
  icon for the executable path, not from the window's `WM_SETICON` icon, so an in-place upgrade can keep
  showing the previous release's icon. `src-tauri/windows/hooks.nsh` (`NSIS_HOOK_POSTINSTALL`) sends
  `SHChangeNotify(SHCNE_ASSOCCHANGED)` after install to drop the cached icon; on a machine that still
  shows a stale one, run `ie4uinit.exe -show` and relaunch the app (or restart Explorer).

## Fonts

- The UI uses the platform's own type: `-apple-system`/SF Pro Text and SF Mono on macOS, Segoe UI and
  Cascadia Mono (Consolas before Windows 11) on Windows, with `system-ui` and the generic families as
  the last fallbacks (`ui/src/tokens.css`, the `--font-sans`/`--font-mono` tokens; every stylesheet
  reads those). No webfont is bundled: the previous Instrument Sans / JetBrains Mono rendered fuzzy at
  the screens' 10–12 px sizes on 1× displays, where native faces are hinted. `-webkit-font-smoothing`
  is left at its default for the same reason (macOS only; WebView2 ignores it).

## Rust toolchain and cache keys

`rust-toolchain.toml` pins an exact compiler version. Bump it in its own PR.
Before every `Swatinem/rust-cache` step, `scripts/read-rust-toolchain.ps1`
exports the pin and rejects non-exact versions, then
`scripts/prune-rust-toolchains.ps1` removes other installed toolchains.
The cache hashes every installed compiler, including the runner's own `stable`;
leaving that alongside the pin changes the key when the runner image changes.
Keep both steps before cache restoration. `cache-prune.yml` removes superseded
Rust and Swift cache generations; the workflows and scripts own current keys.

## PowerShell vs bash in this repo

- CI and `scripts/*.ps1` run under PowerShell 7 on both runners; scripts must stay path-neutral.
- CI Rust steps cost far more on the Windows runner than on macOS (4 cores against Apple Silicon).
  Defender is not the reason (checked 2026-09): the runner image turns off real-time protection
  and excludes `C:\` and `D:\` itself, so the workflows add no exclusions of their own. The
  workspace is on `D:` and every home directory on `C:`, and a hardlink cannot cross drives, so
  every Windows job that runs `bun install` points `BUN_INSTALL_CACHE_DIR` at `RUNNER_TEMP` and
  bun links instead of copying.
  Unpacking the cargo registry sources, which rust-cache makes every run redo, is also slow there
  (about 17 s), so both Windows jobs of `verify.yml` do it in the background while their frontend
  steps run.
  Platform-neutral frontend checks (`bun run test`, `bun run check`) run once on `ubuntu-24.04`
  instead of on both native legs; `bun run build` stays native because `tauri-build` needs
  `ui/dist` before the Rust steps.
- Each native leg is two jobs of `verify.yml`, which `ci.yml` calls once per OS. `lint` runs
  rustfmt, clippy, every `scripts/*.test.ps1`, and then the Windows debug build or the macOS native
  checks, which run the notch helper that clippy's build script stages. `test` runs `cargo test`.
  They start together, so a leg takes the longer of the two instead of their sum. Both compile the
  crate, so each installs bun packages, builds `ui/dist`, and on macOS restores the Swift build
  cache, which only `lint` saves; `test` takes each of those setup steps from `lint` by YAML alias,
  so the two cannot drift. Each has a rust-cache key of its own (`verify-lint-<platform>`,
  `verify-test-<platform>`), so neither overwrites what the other built. The ruleset requires checks
  named `verify-windows` and `verify-macos`, so those are small ubuntu jobs. Each needs only its
  own OS's call, runs with `if: always()` (a skipped required check would count as passing), and
  fails unless every needed result is exactly `success`. They use bash and jq, because pwsh's first
  start on a fresh ubuntu runner took 4-16 s at the end of every run. Measured in the same hour, a
  warm run went from 222 s to 184 s (medians), for about 11 minutes of job time instead of about 7
  and two macOS jobs at once instead of one. GitHub's free plan runs at most 5 macOS jobs at once
  for the whole account, so three pull request runs at once, or two beside a main push (its CI run
  and Bundle's dmg job hold 3), leave a macOS job queued, and the queue eats into that gain.
- On macOS the Rust build script builds the notch helper (`native_build.rs`), and building it
  cold, SDK modules included, was most of the macOS `Lint Rust` step. The macOS jobs cache the
  package's `.build` directory
  through one local action, `.github/actions/restore-swift-build`, keyed on the Swift toolchain and
  the package inputs SwiftPM tracks: `v0-swiftpm-debug-*` for CI, and `v0-swiftpm-release-*`, which
  Bundle saves and Release restores. Only main saves, and `cache-prune.yml` prunes both families.
  SwiftPM rebuilds a source whose modification time differs from the one it recorded, and a
  checkout dates every file at checkout time, so `scripts/stamp-source-times.mjs` first dates each
  tracked file under `src-tauri/macos` from its content: an unchanged file matches the cache and a
  changed one does not. `SideNotch/Info.plist` is not in the key. It reaches the helper only
  through a `-sectcreate` linker flag, which the runner's native SwiftPM build does not track, so
  a restored helper would keep the old plist; `native_build.rs` removes the helper before every
  build to force the link (about 1 s on the runner), and `check-native-notch.mjs` fails a helper
  that embeds another Info.plist. A restored cache takes about 30 s of Swift work out of each macOS
  job's first cargo step (`Lint Rust` in one, `Test Rust` in the other); `Lint Rust` ran at about
  75 s cold and 40-50 s restored, depending on the runner. What it cannot remove is SwiftPM's first
  start on a fresh runner, 10-20 s of launching the tools and compiling manifests, which each macOS
  job pays in its first Swift command. SwiftPM's own `~/Library/Caches/org.swift.swiftpm` stays
  uncached: the notch package has no remote dependencies, so there is nothing in it to keep.
- `ci.yml`'s `layout` job runs `bun run ui:layout` on the pinned Linux image after
  `bunx playwright install --with-deps chromium`, which takes the browser of the lockfile's
  Playwright. It is a required check (docs/development.md, Visual verification). The same job then
  builds the frontend and runs `bun run ui:csp`, every scene of the production build under the
  content security policy (docs/development.md, Content security policy). It shares the job because
  the job already holds Chromium and is required, and a policy break, unlike an advisory, comes from
  the pull request's own code.
- `audit.yml` checks both lockfiles against published advisories on every pull request, every
  push to main and each Monday: `cargo deny check advisories` and `bun audit`. It is not a
  required check: an advisory lands without a change here, and must not block unrelated pull
  requests. For a release, `release.yml` calls the same workflow on the tagged commit in parallel
  with tag validation. Both audits and validation must succeed before either installer can enter
  the signing environment. A failed audit leaves the tag in place and blocks the draft. The audit
  concurrency group has its own prefix because a reusable workflow inherits its caller's name.
  `src-tauri/deny.toml` limits the graph to the two shipped targets, so Linux-only
  crates such as `glib` and `zbus` never fail it, and fails an unmaintained crate only when it is
  a direct dependency. An advisory that does not apply goes in its `ignore` list with a `reason`.
  cargo-deny is a pinned release whose SHA-256 the job verifies. Dependabot does not follow it:
  bump `CARGO_DENY_VERSION` and `CARGO_DENY_SHA256` together by hand, and expect a red weekly run
  when the advisory database outgrows an old cargo-deny, not only when an advisory lands.
  Dependabot (`.github/dependabot.yml`) opens one grouped version-update PR per ecosystem each
  month, and security updates for cargo and Actions as advisories land; it has none for bun.
- Runner labels are pinned to exact images (`ubuntu-24.04`, `windows-2025-vs2026`, `macos-26`) and
  bumped deliberately on their own pull request, like `rust-toolchain.toml`: a `-latest` label moves
  to a new OS on GitHub's schedule. `scripts/workflows.test.mjs` holds the one image per OS that
  every workflow must use, so a bump replaces it and changes every workflow together.
- In this repo's shell tooling, prefer `Join-Path`, `$env:VAR`, `-LiteralPath`; in bash use forward
  slashes and `cygpath -w` when handing paths to Windows programs.
- Resolve a program with `Get-Command <name> -CommandType Application | Select-Object -First 1`.
  `Get-Command` returns every match on PATH, and the `.Source` of several matches is an array that
  `ProcessStartInfo.FileName` joins into one path that does not exist. The `macos-26` image of
  2026-10-21 puts Homebrew's rustup (`/opt/homebrew/opt/rustup/bin`) before `~/.cargo/bin`, so
  `cargo` matches twice there. The first match is the one bash runs.

## Native side notch: macOS

The opt-in side notch is a SwiftUI/AppKit helper bundled under `Contents/Helpers/on-n-off-notch.app`
with its own native application identity. `src-tauri/native_build.rs` compiles it only for macOS;
`tauri.macos.conf.json` adds the binary to the macOS bundle. Building it needs full Xcode:
the macOS 27 SDK redeclares SwiftUI's `@State` as a macro backed by `libSwiftUIMacros.dylib`,
which ships only with Xcode, so a Command Line Tools install fails with "plugin for module
'SwiftUIMacros' not found". Without Xcode, build against the last SDK whose `@State` is a
property wrapper: `SDKROOT=/Library/Developer/CommandLineTools/SDKs/MacOSX26.sdk`. No test
runner is needed either way; native model checks use an executable test target, not XCTest.
The helper has no provider credentials, network listener, or independent login
item. Rust supervises its bounded stdin/stdout protocol and reaps it on shutdown.
A closed parent pipe makes the helper exit, including after a parent crash.
Display UUIDs retain the existing settings format. Screen placement converts
Core Graphics top-left coordinates into AppKit bottom-left coordinates. The helper owns three
non-activating panels (hover pill, rail, popover); hovering never activates it, and only a pinned
popover takes key status so Escape can release it. Live-session rows come from
`~/.claude/sessions/<pid>.json` (the pid is checked with `/bin/ps`) and from Codex rollouts modified
in the last hour; the helper never opens those files itself.

## Native side notch: Windows

Windows has no helper process. One transparent, always-on-top, non-activating Win32 window per
selected display is painted with tiny-skia and presented through `UpdateLayeredWindow`, which
carries the new origin, size and pixels in one call. These behaviours decide whether it works:

- **The notch runs no tao event loop.** tao 0.37 registers its window classes (`Window Class`,
  `Tao Thread Event Target`) once per process, each with a window procedure compiled for the user-event
  type of the loop that registered it first. Tauri's loop always does, so a second
  `EventLoop<WindowMsg>` on the notch thread had its own windows' messages read as Tauri's types: the
  heap corrupted and v0.36.0 to v0.38.0 died with `0xc0000005` at launch whenever the notch was on.
  The notch registers its own class (`on-n-off Side notch`), pumps its own thread's queue and waits
  with `MsgWaitForMultipleObjectsEx` until the presenter's next deadline. tao's
  `EventLoop::run` also ends the process when its loop exits, which would have quit the app when the
  notch was switched off; the notch thread now destroys its window and returns, and a later switch-on
  creates the window again on the class already registered. `tao` stays a dev-dependency for the
  regression test, which runs the notch beside a tao loop of another type in a child test process so
  that a crash or an exit fails it instead of ending the test run.
- **The window procedure only queues input.** `WM_MOUSEMOVE`, `WM_MOUSELEAVE` and `WM_LBUTTONDOWN`
  become `Input` values carrying the client point from `lParam`, and the loop hands them to
  `Presenter::input` (`side_notch/presenter.rs`). `WM_CLOSE` is swallowed: `DefWindowProcW` would
  destroy the window while the loop keeps presenting to it. `WM_MOUSELEAVE` is a local constant
  because the `windows` crate defines it only under `Win32_UI_Controls`, a feature the app does not
  otherwise need.
- **The window must be a bare `WS_POPUP`.** With `WS_CAPTION` or `WS_THICKFRAME`, Windows keeps an
  invisible resize border on the left, right and bottom, so the client area is inset by the border
  width, the layered surface is clipped to it, and the compositor draws a drop shadow and a top
  hairline around what is left. The overlay is created as `WS_POPUP`, and `overlay_style` strips any
  frame bits before every present, which is also what lets the rail reach the screen edge.
- **It stays off the taskbar and out of Alt+Tab** through `WS_EX_TOOLWINDOW`, and never activates
  (`WS_EX_NOACTIVATE`), so a click on it leaves the foreground app focused.
- **Hit testing is per-pixel alpha.** A transparent part of the overlay clicks through to whatever is
  underneath, so the rail's flared ends and the gap beside a popover are not clickable, and
  `WindowFromPoint` is what tells the presenter whether the pointer is on the notch.
- **The pointer poll is the hover input that does not depend on the window.** The overlay turns its
  own `WM_MOUSEMOVE` and `WM_MOUSELEAVE` into hover input too, but a per-pixel-alpha window gets no
  mouse messages over its transparent parts (and the tao window it replaced reported none at all).
  The 80 ms poll has to keep running while the collapsed strip is showing or reaching the strip may
  never open the rail.
- **The text engine hints every pixel size on its own.** A string measured at the point size is not `scale` times
  narrower than the same string rasterised at point x scale, so measurement for layout has to happen
  at the device size and convert back, or a 150 % display drifts by about a fifth on longer labels.
- **The rail has to sit on whole device pixels.** Centring it in a work area that does
  not divide evenly (1032 px tall, say) leaves it on a half pixel, and the window origin
  is the union of the rail with the popover: opening a popover above the rail's top edge
  then shifts that half pixel into the rail's own drawing and every cell visibly jumps.
  `model::layout` snaps the frame with `pixel_aligned`, the `pixelAligned` port.
- **A non-activating overlay cannot take the foreground.** The popover's "Open Limits" and "Open Pull
  requests" links show and raise the main window, but Windows refuses the focus change, so a window
  that was already open behind another app stays behind it and the taskbar button flashes instead.
- **Always on top does not stay on top by itself.** `WS_EX_TOPMOST` at creation sets the flag once,
  and Windows can still stack the window below ordinary ones: on 2026-10-06 a maximized terminal sat
  above the notch and both taskbars while all three kept the flag, so the notch vanished behind it.
  The 500 ms screen poll walks the windows above the overlay (`GW_HWNDPREV`), and when a visible,
  uncloaked window without `WS_EX_TOPMOST` is among them, `keep_on_top` puts the overlay back with
  `SetWindowPos(HWND_TOPMOST)`, neither moving, sizing nor activating it. It acts only when an
  ordinary window is above, so it does not keep re-raising itself over other always-on-top windows,
  though the raise it makes puts the notch above them; it does nothing while a full-screen app has
  the notch suppressed. Not checked: whether an immersive shell window (Start, Search, a toast) is
  visible, uncloaked and not topmost while open, which would re-raise the notch every poll it stays.

- **Text goes through DirectWrite, along the WebView's own path.** GDI's
  `ANTIALIASED_QUALITY` is a 4x4 supersample — exactly 16 coverage levels, and curves that
  stair-step beside the app's WebView text. `win_paint/text.rs` shapes each run with
  `IDWriteFontFace` and rasterises it through `IDWriteGlyphRunAnalysis` in
  `CLEARTYPE_NATURAL_SYMMETRIC`, takes the **3x1 ClearType texture**, and collapses each
  triple by sRGB luminance — what Skia does when Chromium needs a grayscale alpha mask, and
  softer at the stems than DirectWrite's own 1x1 grayscale texture, which comes out a pixel
  narrower per word and harder at the edges. A layered overlay composites per-pixel alpha
  and cannot show subpixel colour; that is the only part of the path it cannot follow.
- **The alpha texture is linear coverage.** Every Windows text stack corrects it for the
  display before blending, and skipping that leaves light text on a dark panel a visible
  step thinner than the same string in the app. The correction is the sRGB display exponent,
  *not* the system's ClearType gamma (`IDWriteRenderingParams::GetGamma`, 1.8 on a default
  install), which lands far too light.
- **The face is the app's own, and so is the weight it resolves to.** `ui/src/tokens.css`
  asks for `-apple-system, BlinkMacSystemFont, "SF Pro Text", "Segoe UI", system-ui,
  sans-serif`; on Windows the first three do not resolve, so the WebView draws in `Segoe UI`
  and the notch asks for the same family (`Tahoma` only as a last resort). That family ships
  300/350/400/600/700 and no 500. CSS would step a 500 request *down* onto regular, but
  Chromium hands the choice to DirectWrite, which steps it *up* onto semibold — so the app's
  own `font-medium` runs render semibold. `installed_face` asks DirectWrite the same
  question, through `GetFirstMatchingFont`; scoring the family by hand instead put every
  percentage on the rail a full weight lighter than the same figure in the app.
- **Glyphs beside text line up on the cap band.** SF Pro's line box happens to sit on its
  cap centre, so the mac design's `HStack` and the app's `flex items-center` both land there.
  Segoe UI's ascent runs far above its cap line and its descender far below, so neither the
  line box nor the whole ink extent lands where the eye expects — centring on the ink drops a
  header mark about a pixel and a half below its title. The DirectWrite adapter's
  `cap_middle_px` (`win_paint/text.rs`) gives the cap offset from the real font metrics. When no
  face loads, nothing is measured or drawn and the metrics fall back to an ascent of 0.8 em and a
  cap band of 0.7 em, so a mark still centres 0.35 em above the baseline.
- **Typography is checked against the app engine, not by eye.**
  `win_paint::visual::specimen` renders every size and weight the notch draws on one sheet.
  Rebuild the same rows as HTML and render them with `msedge --headless`, once plain and
  once with `--disable-lcd-text` — the WebView sits between those two. Advance widths and
  ink centroids should match outright and total ink to a few per cent. Measure
  alpha-weighted: a premultiplied PNG read as RGB reports every partial pixel as solid.

Win11 is the floor (`CurrentBuildNumber` >= 22000); the settings card says so on older builds.

## System tray

Added 2026-09 with the Windows tray. `tray.rs` holds both platforms. `hides_on_close` takes the
platform as a parameter rather than reading the `HIDES_ALL_ON_CLOSE` constant, so both CI legs
assert both policies instead of each checking only its own; a single test pins the constant to
the leg it is running on.

| | Windows | macOS |
|---|---|---|
| What the icon is | the app itself — left click raises the main window, right click opens the menu | the Limits popover; no menu |
| Icon format | full colour: Windows draws the bitmap as-is, so a template image arrives as a black square | monochrome template (`icon_as_template(true)`) |
| Closing the main window | quits, unless the user turned `closeToTray` on — then `hide()` | always hides; the Dock icon brings it back through `RunEvent::Reopen` |
| Taskbar button | `hide()` removes it on its own; `set_skip_taskbar` is for a **visible** window and is unsupported on macOS | n/a |
| Second launch while hidden | starts a whole second process — two tray icons, two notch overlays, two monitors — unless `tauri-plugin-single-instance` is registered **before every other plugin** | the bundle is already single-instance; a Finder re-launch emits `RunEvent::Reopen` |

`tauri-plugin-single-instance` keys its mutex on the bundle identifier alone (`{identifier}-sim`),
which a dev build shares with the installed app and with every other worktree. Registered
unconditionally it would make `bun run tauri dev` raise whatever on-n-off is already running
instead of starting, which the parallel-worktree model in AGENTS.md depends on. So it sits behind
the default `single-instance` cargo feature: `tauri dev` builds with `--no-default-features` and
drops it, while `tauri build` keeps it. A cargo feature rather than `debug_assertions` because
`cargo clippy --all-features` — the PR gate — still compiles the branch, and because
`tauri build --debug` produces an installed-shaped app that *should* have it.

The `closeToTray` flag is mirrored in an atomic that `tray::setup` seeds before the event loop
starts, so the close handler never reads the settings file on the event-loop thread; macOS keeps
no mirror at all, because it hides on close whatever the setting says.
