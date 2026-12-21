import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const skip = globalThis.Bun?.YAML ? false : "needs Bun's YAML parser";
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const directory = join(root, ".github", "workflows");
const load = (name) => globalThis.Bun.YAML.parse(readFileSync(join(directory, `${name}.yml`), "utf8"));
const workflows = () => readdirSync(directory).filter((file) => file.endsWith(".yml")).map((file) => file.slice(0, -4)).sort();

function step(job, name) {
  const index = job.steps.findIndex((candidate) => candidate.name === name);
  assert.notEqual(index, -1, `no step named "${name}"`);
  return { index, ...job.steps[index] };
}

function firstBuild(job) {
  const index = job.steps.findIndex((candidate) =>
    /cargo (clippy|test|build)|tauri build|build-bundle\.ps1/.test(candidate.run ?? ""));
  assert.notEqual(index, -1, "no step builds the crate");
  return index;
}

const pinnedImages = { ubuntu: "ubuntu-24.04", windows: "windows-2025-vs2026", macos: "macos-26" };

const verifyWorkflow = "./.github/workflows/verify.yml";
const auditWorkflow = "./.github/workflows/audit.yml";
const verifyCalls = () => Object.entries(load("ci").jobs).filter(([, job]) => job.uses === verifyWorkflow);
const lint = () => load("verify").jobs.lint;
const testJob = () => load("verify").jobs.test;

function runnerLegs(job) {
  if (job.uses === verifyWorkflow) return [{ platform: job.with.platform, label: job.with.os }];
  if (job.uses === auditWorkflow) return Object.values(load("audit").jobs).flatMap(runnerLegs);
  if (job["runs-on"] === "${{ inputs.os }}") return verifyCalls().flatMap(([, call]) => runnerLegs(call));
  return String(job["runs-on"]).startsWith("${{")
    ? job.strategy.matrix.include.map((entry) => ({ platform: entry.platform, label: entry.os }))
    : [{ platform: "", label: job["runs-on"] }];
}

test("every job runs on its OS's pinned runner image", { skip }, () => {
  assert.deepEqual(readdirSync(directory).filter((file) => !file.endsWith(".yml")), [], "every workflow is a .yml file the tests read");
  for (const name of workflows()) {
    for (const [id, job] of Object.entries(load(name).jobs)) {
      for (const { label } of runnerLegs(job)) {
        const os = String(label).split("-")[0];
        assert.ok(Object.hasOwn(pinnedImages, os), `${name}.yml ${id} runs on ${label}, an OS with no pinned image`);
        assert.equal(label, pinnedImages[os], `${name}.yml ${id} runs on ${label}, not the pinned ${os} image`);
      }
    }
  }
});

test("release builds each platform on the image of the Bundle cache it restores", { skip }, () => {
  const bundle = load("bundle").jobs.bundle;
  const release = load("release").jobs.build;
  const sharedKey = (job) => step(job, "Cache Rust dependencies").with["shared-key"];
  assert.equal(sharedKey(release), sharedKey(bundle));
  const legs = (job) => runnerLegs(job).map(({ platform, label }) => `${platform}:${label}`).sort();
  assert.deepEqual(legs(release), legs(bundle));
});

test("verify, bundle and release share one env block, which rust-cache hashes into its key", { skip }, () => {
  const env = load("verify").env;
  assert.deepEqual(env, { CARGO_INCREMENTAL: 0, CARGO_PROFILE_DEV_DEBUG: 0, CARGO_TERM_COLOR: "always" });
  assert.deepEqual(load("bundle").env, env);
  assert.deepEqual(load("release").env, env);
  assert.equal(load("ci").env, undefined, "ci.yml's env would not reach the verify jobs");
});

test("rustfmt fails the lint job before the cache restore and the slower setup", { skip }, () => {
  const format = step(lint(), "Check Rust formatting");
  assert.equal(format.index, step(lint(), "Drop unpinned toolchains").index + 1);
  assert.ok(format.index < step(lint(), "Cache Rust dependencies").index);
});

test("only pull request runs cancel an in-progress run", { skip }, () => {
  const pullRequestsOnly = "${{ github.event_name == 'pull_request' }}";
  const cancels = { ci: pullRequestsOnly, audit: pullRequestsOnly, verify: undefined, bundle: false, release: false, "cache-prune": false };
  assert.deepEqual(workflows(), Object.keys(cancels).sort(), "every workflow declares whether it cancels a run in progress");
  for (const [name, cancel] of Object.entries(cancels)) {
    assert.equal(load(name).concurrency?.["cancel-in-progress"], cancel, name);
  }
  assert.equal(load("verify").concurrency, undefined, "verify.yml runs under ci.yml's group");
});

test("a failing frontend check does not hide the result of the next one", { skip }, () => {
  const frontend = load("ci").jobs.frontend;
  for (const name of ["Type-check frontend", "Test release scripts and workflow contracts", "Check the bundled license notice"]) {
    assert.match(String(step(frontend, name).if), /!cancelled\(\)/, name);
  }
});

test("a hung test run or release upload ends at its step, not the job timeout", { skip }, () => {
  assert.equal(step(testJob(), "Test Rust")["timeout-minutes"], 15);
  const upload = step(load("release").jobs["publish-draft"], "Upload and reconcile draft assets");
  assert.ok(upload["timeout-minutes"] <= 10);
  assert.match(upload.run, /WaitForExit\(\d+\)/, "each upload attempt waits a bounded time");
});

test("no workflow spends a step on Defender exclusions the runner image already has", { skip }, () => {
  for (const name of ["ci", "verify", "bundle", "release"]) {
    for (const [id, job] of Object.entries(load(name).jobs)) {
      for (const candidate of job.steps ?? []) {
        assert.doesNotMatch(candidate.run ?? "", /MpPreference/, `${name}.yml ${id}: ${candidate.name}`);
      }
    }
  }
});

const swiftCacheAction = "./.github/actions/restore-swift-build";
const loadAction = (path) => globalThis.Bun.YAML.parse(readFileSync(join(root, path, "action.yml"), "utf8"));
const swiftJobs = () => [
  { name: "verify lint", job: lint(), configuration: "debug", saves: true },
  { name: "verify test", job: testJob(), configuration: "debug", saves: false },
  { name: "bundle", job: load("bundle").jobs.bundle, configuration: "release", saves: true },
  { name: "release", job: load("release").jobs.build, configuration: "release", saves: false },
];
const swiftBuildDirectories = ["src-tauri/macos/SideNotch/.build"];
const lines = (text) => String(text).trim().split("\n").map((line) => line.trim());
const keyFields = (key) => key.replace(/\$\{\{.*?\}\}/g, "EXPR").split("-");

test("macOS jobs restore the Swift build cache through one action, before building", { skip }, () => {
  for (const { name, job, configuration } of swiftJobs()) {
    const restore = step(job, "Restore Swift build cache");
    assert.equal(restore.if, "runner.os == 'macOS'", name);
    assert.equal(restore.uses, swiftCacheAction, name);
    assert.deepEqual(restore.with, { configuration }, name);
    assert.ok(restore.index > step(job, "Set up Bun").index, `${name}: the action stamps sources with bun`);
    assert.ok(restore.index < firstBuild(job), `${name}: restored and stamped before the build script's first swift build`);
  }
});

test("the Swift cache action keys on the toolchain and the inputs SwiftPM tracks, then stamps sources", { skip }, () => {
  const action = loadAction(swiftCacheAction);
  assert.equal(action.runs.using, "composite");
  const toolchain = step(action.runs, "Identify the Swift toolchain");
  const restore = step(action.runs, "Restore the package's build directory");
  const stamp = step(action.runs, "Stamp Swift sources with their content");
  assert.match(toolchain.run, /xcode-select --print-path/);
  assert.match(toolchain.run, /version\.plist/);
  assert.doesNotMatch(toolchain.run, /xcrun/, "no Swift start-up just to name the toolchain");
  assert.match(toolchain.run, /-cnotin 'debug', 'release'/);
  assert.match(restore.uses, /^actions\/cache\/restore@[0-9a-f]{40}$/, "pinned by commit");
  assert.deepEqual(lines(restore.with.path), swiftBuildDirectories);
  const key = restore.with.key;
  assert.ok(key.startsWith("v0-swiftpm-${{ inputs.configuration }}-${{ runner.os }}-${{ runner.arch }}-${{ steps.toolchain.outputs.toolchain }}-"), key);
  for (const input of ["Package.swift", "Package.resolved", "Sources/**", "Tests/**"]) {
    assert.ok(key.includes(`'src-tauri/macos/*/${input}'`), `the key hashes ${input}`);
  }
  assert.doesNotMatch(key, /Info\.plist/);
  assert.match(step(lint(), "Check native notch models and lifecycle").run, /bun scripts\/check-native-notch\.mjs src-tauri\/target\/debug\/on-n-off-notch/);
  assert.ok(key.endsWith("}}"));
  assert.equal(restore.with["restore-keys"].trim(), key.slice(0, key.lastIndexOf("${{")));
  assert.ok(toolchain.index < restore.index);
  assert.ok(restore.index < stamp.index);
  assert.equal(stamp.run.trim(), "bun scripts/stamp-source-times.mjs src-tauri/macos");
  for (const candidate of action.runs.steps.filter((candidate) => candidate.run)) assert.equal(candidate.shell, "pwsh", candidate.name);
  assert.equal(action.outputs["cache-hit"].value, "${{ steps.restore.outputs.cache-hit }}");
  assert.equal(action.outputs["cache-primary-key"].value, "${{ steps.restore.outputs.cache-primary-key }}");
});

const pruneGroup = (key) => key.split("-").slice(0, -2).join("-");

test("cache-prune groups a key on the fields before its two generation hashes", { skip }, () => {
  const prune = step(load("cache-prune").jobs.prune, "Delete superseded cache generations");
  for (const family of ["v0-rust-*", "v0-swiftpm-*"]) assert.ok(prune.run.includes(`'${family}'`), family);
  assert.match(prune.run, /Group-Object \{ \$fields = \$_\.key -split '-'; \$fields\[0\.\.\(\$fields\.Count - 3\)\] -join '-' \}/);
  const fields = keyFields(step(loadAction(swiftCacheAction).runs, "Restore the package's build directory").with.key);
  assert.deepEqual(fields, ["v0", "swiftpm", "EXPR", "EXPR", "EXPR", "EXPR", "EXPR"]);
});

test("every CI and Bundle job that saves the Rust cache has a key of its own, saved only from main", { skip }, () => {
  const cache = (job) => step(job, "Cache Rust dependencies").with;
  assert.equal(cache(lint())["shared-key"], "verify-lint-${{ inputs.platform }}");
  assert.equal(cache(testJob())["shared-key"], "verify-test-${{ inputs.platform }}");
  for (const job of [lint(), testJob()]) {
    assert.equal(cache(job)["save-if"], "${{ github.ref == 'refs/heads/main' }}");
    assert.equal(cache(job).workspaces, "src-tauri");
  }
  assert.deepEqual(load("bundle").on, { push: { branches: ["main"] } });
  assert.equal(cache(load("release").jobs.build)["save-if"], false);
  const rustOs = { windows: "Windows_NT-x64", macos: "Darwin-arm64" };
  const groups = new Map();
  const add = (sharedKey, platform, owner) => {
    const key = `v0-rust-${sharedKey.replace(/\$\{\{ (inputs|matrix)\.platform \}\}/, platform)}-${rustOs[platform]}-15b2903b-f310a12c`;
    const group = pruneGroup(key);
    assert.ok(!groups.has(group), `${owner} and ${groups.get(group)} share the prune group ${group}`);
    groups.set(group, owner);
  };
  for (const [, call] of verifyCalls()) {
    for (const [id, job] of Object.entries(load("verify").jobs)) add(cache(job)["shared-key"], call.with.platform, `verify ${id} ${call.with.platform}`);
  }
  for (const { platform } of runnerLegs(load("bundle").jobs.bundle)) add(cache(load("bundle").jobs.bundle)["shared-key"], platform, `bundle ${platform}`);
  assert.equal(groups.size, 6);
});

test("release restores the Swift build cache that Bundle saves", { skip }, () => {
  const restore = (workflow, job) => step(load(workflow).jobs[job], "Restore Swift build cache");
  assert.equal(restore("release", "build").uses, restore("bundle", "bundle").uses);
  assert.deepEqual(restore("release", "build").with, restore("bundle", "bundle").with);
});

test("only pushes to main save the Swift build cache, one job per key family", { skip }, () => {
  for (const { name, job } of swiftJobs().filter(({ saves }) => saves)) {
    const restore = step(job, "Restore Swift build cache");
    const save = step(job, "Save Swift build cache");
    assert.match(save.uses, /^actions\/cache\/save@[0-9a-f]{40}$/, name);
    assert.equal(save.if, "runner.os == 'macOS' && github.ref == 'refs/heads/main' && steps.swift-cache.outputs.cache-hit != 'true'", name);
    assert.equal(restore.id, "swift-cache", name);
    assert.equal(save.with.key, "${{ steps.swift-cache.outputs.cache-primary-key }}", name);
    assert.deepEqual(lines(save.with.path), swiftBuildDirectories, name);
    assert.equal(save.index, job.steps.length - 1, `${name}: saved after every step that builds Swift`);
  }
  const restoreOnly = swiftJobs().filter(({ saves }) => !saves).flatMap(({ job }) => job.steps);
  for (const candidate of [...restoreOnly, ...loadAction(swiftCacheAction).runs.steps]) {
    assert.doesNotMatch(candidate.uses ?? "", /^actions\/cache(\/save)?@/, candidate.name);
  }
});

test("every Windows job that installs bun packages keeps bun's install cache on the workspace drive", { skip }, () => {
  for (const [name, job] of [["verify lint", lint()], ["verify test", testJob()], ["bundle", load("bundle").jobs.bundle], ["release", load("release").jobs.build]]) {
    const cache = step(job, "Keep the bun cache on the workspace drive");
    assert.equal(cache.if, "runner.os == 'Windows'", name);
    assert.match(cache.run, /BUN_INSTALL_CACHE_DIR=\$\(Join-Path \$env:RUNNER_TEMP /, name);
    assert.match(cache.run, />> \$env:GITHUB_ENV/, name);
    assert.ok(cache.index < step(job, "Install frontend dependencies").index, name);
  }
  for (const name of ["ci", "verify", "bundle", "release"]) {
    for (const [id, job] of Object.entries(load(name).jobs)) {
      const onWindows = runnerLegs(job).some(({ label }) => String(label).startsWith("windows"));
      if (!onWindows || !(job.steps ?? []).some((candidate) => /bun install/.test(candidate.run ?? ""))) continue;
      assert.ok(job.steps.some((candidate) => candidate.name === "Keep the bun cache on the workspace drive"), `${name}.yml ${id}`);
    }
  }
});

test("the Windows verify jobs unpack Rust dependencies in the background before the first build", { skip }, () => {
  for (const verify of [lint(), testJob()]) backgroundFetch(verify);
});

function backgroundFetch(verify) {
  const start = step(verify, "Start fetching Rust dependencies");
  const finish = step(verify, "Finish fetching Rust dependencies");
  for (const candidate of [start, finish]) assert.equal(candidate.if, "runner.os == 'Windows'", candidate.name);
  assert.match(start.run, /Start-Process pwsh/);
  assert.match(start.run, /cargo fetch --manifest-path src-tauri\/Cargo\.toml --locked --target host-tuple /);
  assert.doesNotMatch(start.run, /rustc -vV/, "cargo resolves the host itself");
  assert.ok(start.index > step(verify, "Cache Rust dependencies").index, "the fetch needs the restored registry");
  assert.ok(start.index < step(verify, "Install frontend dependencies").index, "the fetch overlaps the frontend steps");
  assert.ok(finish.index > step(verify, "Build frontend").index, "nothing is left to overlap after the frontend build");
  assert.ok(finish.index < firstBuild(verify), "the fetch finishes before the first build");
  assert.match(start.run, /finally \{/, "the fetch reports its result however its script ends");
  assert.match(finish.run, /WaitForExit\(\d+\)/, "the wait is bounded");
  for (const candidate of [start, finish]) {
    assert.match(candidate.run, /StartTime\.Ticks/, `${candidate.name}: a reused process id is never waited on or ended`);
  }
  assert.match(finish.run, /exit 0\s*$/, "a failed fetch never fails the job");
}

const requiredChecks = ["frontend", "verify-windows", "verify-macos", "layout"];
const aggregators = { "verify-windows": "windows", "verify-macos": "macos" };

test("both OSes run the lint and the test job, neither of which can be skipped", { skip }, () => {
  const calls = Object.fromEntries(verifyCalls().map(([id, call]) => [id, call]));
  assert.deepEqual(Object.keys(calls).sort(), ["macos", "windows"]);
  for (const [id, call] of Object.entries(calls)) {
    assert.deepEqual(call.with, { platform: id, os: pinnedImages[id] }, id);
    assert.equal(call.if, undefined, `${id}: the call always runs`);
  }
  const jobs = load("verify").jobs;
  assert.deepEqual(Object.keys(jobs).sort(), ["lint", "test"]);
  for (const [id, job] of Object.entries(jobs)) {
    assert.equal(job["runs-on"], "${{ inputs.os }}", id);
    assert.equal(job.if, undefined, `${id} has no condition that could skip it`);
  }
  const runs = (job) => job.steps.map((candidate) => candidate.run ?? "").join("\n");
  assert.match(runs(lint()), /cargo fmt /);
  assert.match(runs(lint()), /cargo clippy /);
  assert.match(runs(lint()), /tauri build --debug --no-bundle/);
  assert.match(runs(lint()), /check-native-notch\.mjs/);
  assert.match(runs(testJob()), /cargo test /);
  assert.doesNotMatch(runs(testJob()), /cargo (fmt|clippy)|tauri build|\.test\.ps1/);
  for (const job of [lint(), testJob()]) assert.equal(job["timeout-minutes"], 45);
});

test("the test job's setup is the lint job's, step for step and in the same order", { skip }, () => {
  const own = ["Cache Rust dependencies", "Test Rust"];
  assert.deepEqual(testJob().steps.map((candidate) => candidate.name), [
    "Check out repository",
    "Keep the bun cache on the workspace drive",
    "Set up Bun",
    "Read pinned Rust toolchain",
    "Set up Rust",
    "Drop unpinned toolchains",
    "Restore Swift build cache",
    "Cache Rust dependencies",
    "Start fetching Rust dependencies",
    "Install frontend dependencies",
    "Build frontend",
    "Finish fetching Rust dependencies",
    "Test Rust",
  ]);
  let previous = -1;
  for (const candidate of testJob().steps.filter(({ name }) => !own.includes(name))) {
    const { index, ...shared } = step(lint(), candidate.name);
    assert.deepEqual(candidate, shared, candidate.name);
    assert.ok(index > previous, `${candidate.name} runs in the lint job's order`);
    previous = index;
  }
  const cache = (job) => {
    const { index: _, ...rest } = step(job, "Cache Rust dependencies");
    return { ...rest, with: { ...rest.with, "shared-key": "the job's own" } };
  };
  assert.deepEqual(cache(testJob()), cache(lint()));
});

test("the lint jobs run every PowerShell script test, and the test jobs none", { skip }, () => {
  const scripts = readdirSync(join(root, "scripts")).filter((file) => file.endsWith(".test.ps1")).sort();
  assert.ok(scripts.length >= 5, scripts.join(", "));
  const runsIn = (job) => job.steps.flatMap((candidate) => candidate.run?.match(/scripts\/[\w-]+\.test\.ps1/g) ?? []).map((path) => path.slice("scripts/".length));
  assert.deepEqual(runsIn(lint()).sort(), scripts);
  assert.deepEqual(runsIn(testJob()), []);
  for (const script of scripts) {
    const index = lint().steps.findIndex((candidate) => candidate.run?.includes(`scripts/${script}`));
    assert.ok(index > step(lint(), "Install frontend dependencies").index && index < firstBuild(lint()), script);
  }
});

test("each required check is exactly one ci.yml job, and no verify run carries a required check's name", { skip }, () => {
  const ci = load("ci").jobs;
  const names = Object.values(ci).map((job) => job.name);
  for (const required of requiredChecks) assert.equal(names.filter((name) => name === required).length, 1, required);
  const calledRuns = verifyCalls().flatMap(([, call]) => Object.values(load("verify").jobs).map((job) => `${call.name} / ${job.name}`));
  assert.deepEqual(calledRuns.sort(), ["macos / lint", "macos / test", "windows / lint", "windows / test"]);
  for (const name of calledRuns) assert.ok(!requiredChecks.includes(name), name);
  assert.equal(ci.frontend.name, "frontend");
});

test("each required verify check needs only its own OS and fails unless every needed job succeeded", { skip }, () => {
  const ci = load("ci").jobs;
  for (const [name, call] of Object.entries(aggregators)) {
    const job = ci[name];
    assert.equal(job.name, name);
    assert.deepEqual([job.needs].flat(), [call], `${name} needs only the ${call} jobs`);
    assert.equal(job.if, "always()", `${name} runs, and so reports, even when a needed job failed or was cancelled`);
    assert.equal(job["runs-on"], pinnedImages.ubuntu);
    assert.equal(job.steps.length, 1);
    const [check] = job.steps;
    assert.equal(check.env.NEEDS, "${{ toJSON(needs) }}");
    assert.equal(check.shell, "bash", "pwsh's first start on a fresh ubuntu runner took 4-16 s");
    assert.match(check.run, /all\(\.\[\]; \.result == "success"\)/, "anything but exactly success fails");
    assert.match(check.run, /exit 1/);
  }
  assert.deepEqual(ci["verify-macos"].steps, ci["verify-windows"].steps);
});

const bash = globalThis.Bun?.which?.("bash");
const jq = globalThis.Bun?.which?.("jq");
test("the aggregator step fails for every result but success, and when it needs nothing", { skip: skip || (bash && jq ? false : "needs bash and jq") }, async () => {
  const script = load("ci").jobs["verify-windows"].steps[0].run;
  const outcome = async (needs) => {
    const child = globalThis.Bun.spawn([bash, "--noprofile", "--norc", "-eo", "pipefail", "-c", script], {
      env: { ...process.env, NEEDS: JSON.stringify(needs) },
      stdout: "pipe",
      stderr: "pipe",
    });
    const [code, stdout, stderr] = await Promise.all([child.exited, new Response(child.stdout).text(), new Response(child.stderr).text()]);
    return { code, stdout, output: `${JSON.stringify(needs)}\n${stdout}${stderr}` };
  };
  const one = (result) => ({ windows: { result, outputs: {} } });
  const passing = [one("success"), { lint: { result: "success" }, test: { result: "success" } }];
  const failing = [
    ...["failure", "cancelled", "skipped", "Success", ""].map(one),
    { windows: { outputs: {} } },
    { lint: { result: "success" }, test: { result: "skipped" } },
    {},
  ];
  const results = await Promise.all([...passing, ...failing].map(outcome));
  for (const { code, output } of results.slice(0, passing.length)) assert.equal(code, 0, output);
  for (const { code, output } of results.slice(passing.length)) assert.notEqual(code, 0, output);
  assert.match(results[passing.length].stdout, /^::error title=windows::windows finished as "failure", not "success"\.$/m);
});

test("CI's triggers are exactly every pull request to main and every push to main, with no filter", { skip }, () => {
  assert.deepEqual(load("ci").on, { pull_request: { branches: ["main"] }, push: { branches: ["main"] } });
});

test("the layout check runs the header scenes in CI on every run, can fail, keeps its captures, and is required", { skip }, () => {
  const layout = load("ci").jobs.layout;
  assert.equal(layout.name, "layout");
  assert.ok(requiredChecks.includes(layout.name));
  assert.equal(layout["runs-on"], pinnedImages.ubuntu);
  assert.equal(layout.if, undefined);
  assert.equal(layout.needs, undefined);
  assert.equal(layout["continue-on-error"], undefined);
  const install = step(layout, "Install Chromium for the layout check");
  const check = step(layout, "Check the Limits card and popover header layout");
  assert.equal(check.run, "bun run ui:layout");
  assert.equal(check.if, undefined);
  assert.equal(check["continue-on-error"], undefined);
  assert.ok(install.index < check.index);
  for (const bounded of [install, check]) assert.ok(bounded["timeout-minutes"] <= 10, bounded.name);
  const captures = step(layout, "Keep the layout captures");
  assert.equal(captures.if, "failure()");
  assert.equal(captures.with.path, check.env.UI_SHOTS_DIR);
  const packageJson = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
  assert.equal(packageJson.scripts["ui:layout"], "bun scripts/ui-shots.mjs --layout");
});

const auditChecks = {
  rust: { name: "Check Rust dependencies against the RustSec advisories", run: "cargo deny --locked --manifest-path src-tauri/Cargo.toml check advisories" },
  javascript: { name: "Check JavaScript dependencies against the GitHub advisories", run: "bun audit" },
};

test("the dependency audit checks both lockfiles on every pull request, every push to main and every week", { skip }, () => {
  const audit = load("audit");
  assert.deepEqual(audit.on, {
    pull_request: { branches: ["main"] },
    push: { branches: ["main"] },
    schedule: [{ cron: "17 9 * * 1" }],
    workflow_dispatch: null,
    workflow_call: null,
  });
  assert.deepEqual(audit.permissions, { contents: "read" });
  assert.deepEqual(Object.keys(audit.jobs).sort(), Object.keys(auditChecks).sort());
  for (const [id, { name, run }] of Object.entries(auditChecks)) {
    const job = audit.jobs[id];
    for (const key of ["if", "continue-on-error", "permissions"]) assert.equal(job[key], undefined, `${id} ${key}`);
    const check = step(job, name);
    assert.equal(check.run.trim(), run);
    for (const key of ["if", "continue-on-error"]) assert.equal(check[key], undefined, `${name} ${key}`);
  }
});

test("signing waits for tag validation and both dependency checks on this release commit", { skip }, () => {
  const { audit, build, "publish-draft": publish } = load("release").jobs;
  assert.deepEqual(audit, { uses: auditWorkflow });
  assert.match(load("audit").concurrency.group, /^audit-/);
  assert.deepEqual(build.needs.toSorted(), ["audit", "validate"]);
  assert.equal(build.environment, "release");
  assert.equal(publish.needs, "build");
  for (const job of [build, publish]) {
    assert.equal(job.if, undefined);
    assert.equal(job["continue-on-error"], undefined);
  }
});

test("the dependency audit is never a required check, so a new advisory cannot block unrelated pull requests", { skip }, () => {
  for (const [id, job] of Object.entries(load("audit").jobs)) assert.ok(!requiredChecks.includes(job.name ?? id), id);
});

test("cargo-deny comes from a pinned release whose checksum is verified before it runs", { skip }, () => {
  const audit = load("audit");
  assert.match(String(audit.env.CARGO_DENY_VERSION), /^\d+\.\d+\.\d+$/);
  assert.match(String(audit.env.CARGO_DENY_SHA256), /^[0-9a-f]{64}$/);
  const install = step(audit.jobs.rust, "Install cargo-deny");
  assert.equal(install.shell ?? audit.jobs.rust.defaults?.run?.shell ?? audit.defaults.run.shell, "bash", "bash -e stops the step at a failed checksum");
  assert.match(install.run, /\/releases\/download\/\$\{CARGO_DENY_VERSION\}\//);
  assert.match(install.run, /^echo "\$\{CARGO_DENY_SHA256\}  \S+" \| sha256sum -c -$/m);
  assert.ok(install.index < step(audit.jobs.rust, auditChecks.rust.name).index);
});

test("deny.toml audits the shipped targets with every feature and gives each ignored advisory a reason", { skip: globalThis.Bun?.TOML ? false : "needs Bun's TOML parser" }, () => {
  const deny = globalThis.Bun.TOML.parse(readFileSync(join(root, "src-tauri", "deny.toml"), "utf8"));
  assert.deepEqual(deny.graph, { targets: ["aarch64-apple-darwin", "x86_64-pc-windows-msvc"], "all-features": true });
  assert.equal(deny.advisories.unmaintained, "workspace");
  for (const entry of deny.advisories.ignore ?? []) {
    assert.match(String(entry.id), /^RUSTSEC-\d{4}-\d{4}$/);
    assert.ok(entry.reason?.trim(), entry.id);
  }
});

test("Dependabot keeps the pins of every workflow and local action current", { skip }, () => {
  const dependabot = globalThis.Bun.YAML.parse(readFileSync(join(root, ".github", "dependabot.yml"), "utf8"));
  const actions = dependabot.updates.find((update) => update["package-ecosystem"] === "github-actions");
  const local = readdirSync(join(root, ".github", "actions"), { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => `/.github/actions/${entry.name}`);
  assert.deepEqual([...actions.directories].sort(), ["/", ...local].sort());
});

test("both release checksum files come from the tested LF writer", { skip }, () => {
  const release = load("release");
  for (const [job, name, output] of [
    ["build", "Record staged asset checksums", "STAGED_SHA256SUMS."],
    ["publish-draft", "Prepare draft release and updater feed", "SHA256SUMS.txt"],
  ]) {
    const run = step(release.jobs[job], name).run;
    assert.match(run, /\.\/scripts\/write-checksums\.ps1/, name);
    assert.ok(run.includes(output), `${name} writes ${output}`);
  }
  assert.doesNotMatch(readFileSync(join(directory, "release.yml"), "utf8"), /WriteAllLines/);
});

test("the required layout job also runs every scene of the production build under the content security policy", { skip }, () => {
  const layout = load("ci").jobs.layout;
  assert.ok(requiredChecks.includes(layout.name));
  const layoutCheck = step(layout, "Check the Limits card and popover header layout");
  const build = step(layout, "Build frontend");
  const check = step(layout, "Check every scene under the content security policy");
  const captures = step(layout, "Keep the layout captures");
  assert.equal(build.run, "bun run build");
  assert.equal(check.run, "bun run ui:csp");
  assert.ok(layoutCheck.index < build.index && build.index < check.index && check.index < captures.index);
  for (const bounded of [build, check]) {
    assert.ok(bounded["timeout-minutes"] <= 10, bounded.name);
    assert.equal(bounded.if, "${{ !cancelled() && steps.install.outcome == 'success' }}", `${bounded.name} reports even when the layout check failed`);
    assert.equal(bounded["continue-on-error"], undefined, bounded.name);
  }
  assert.ok(check.env.UI_SHOTS_DIR.startsWith(`${captures.with.path}/`), "a failed policy run keeps its captures");
  const packageJson = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
  assert.equal(packageJson.scripts["ui:csp"], "bun scripts/ui-shots.mjs --csp");
});

test("every step a CI job's conditions wait on exists in that job, so no check is skipped by a missing id", { skip }, () => {
  for (const [name, job] of Object.entries(load("ci").jobs)) {
    const ids = new Set((job.steps ?? []).map((candidate) => candidate.id).filter(Boolean));
    for (const candidate of job.steps ?? []) {
      for (const [, id] of String(candidate.if ?? "").matchAll(/steps\.([\w-]+)\./g)) {
        assert.ok(ids.has(id), `${name} › ${candidate.name} waits on steps.${id}, which the job does not have`);
      }
    }
  }
});

test("every installer build installs the pinned cargo-about first, for the bundled license notice", { skip }, () => {
  for (const [name, job] of [["bundle", load("bundle").jobs.bundle], ["release", load("release").jobs.build]]) {
    const install = step(job, "Install cargo-about");
    assert.equal(install.run, "./scripts/install-cargo-about.ps1", name);
    assert.equal(install.if, undefined, `${name} installs cargo-about for every installer kind`);
    const build = job.steps.findIndex((candidate) => /scripts\/build-bundle\.ps1/.test(candidate.run ?? ""));
    assert.notEqual(build, -1, `${name} builds no bundle`);
    assert.ok(install.index < build, `${name} installs cargo-about before it builds the bundle`);
  }
});

test("bundle and release launch the app they built, with the side notch on, before keeping it", { skip }, () => {
  for (const [name, job] of [["bundle", load("bundle").jobs.bundle], ["release", load("release").jobs.build]]) {
    const launch = step(job, "Launch the built app with the side notch on");
    const build = job.steps.findIndex((candidate) => /scripts\/build-bundle\.ps1/.test(candidate.run ?? ""));
    assert.notEqual(build, -1, `${name} builds no bundle`);
    assert.ok(build < launch.index, `${name} launches the app after building it`);
    assert.equal(launch.run, "./scripts/launch-smoke.ps1 -InstallerKind $env:INSTALLER_KIND", name);
    assert.equal(launch.env.INSTALLER_KIND, "${{ matrix.installer }}", name);
    assert.ok(launch["timeout-minutes"] <= 5, `${name} bounds the launch`);
    assert.equal(launch.if, undefined, `${name} launches every installer kind`);
    assert.equal(launch["continue-on-error"], undefined, `${name} fails on a launch crash`);
  }
  const release = load("release").jobs.build;
  assert.ok(step(release, "Launch the built app with the side notch on").index < step(release, "Record staged asset checksums").index,
    "a release build that crashes at launch is never kept");
  const notchClass = /const CLASS: PCWSTR = w!\("([^"]+)"\);/.exec(readFileSync(join(root, "src-tauri", "src", "side_notch", "win_window.rs"), "utf8"));
  assert.ok(notchClass, "win_window.rs names the notch window class");
  const smoke = readFileSync(join(root, "scripts", "launch-smoke.ps1"), "utf8");
  assert.ok(smoke.includes(`WindowClass = "${notchClass[1]}"`), `launch-smoke.ps1 waits for the "${notchClass[1]}" window the notch opens`);
  const windowWait = /\[int\] \$WindowSeconds = (\d+)/.exec(smoke);
  assert.ok(windowWait && Number(windowWait[1]) >= 60, "the notch window is awaited past the cold starts a fresh runner takes (OS.md, Packaging and updates)");
});

test("every pull request generates the license notice, so a new license fails before it reaches main", { skip }, () => {
  const frontend = load("ci").jobs.frontend;
  const install = step(frontend, "Install cargo-about");
  const check = step(frontend, "Check the bundled license notice");
  assert.equal(install.run, "./scripts/install-cargo-about.ps1");
  assert.ok(install.index < check.index);
  assert.match(check.run, /^bun scripts\/third-party-licenses\.mjs /);
  assert.equal(check.env.RUSTUP_TOOLCHAIN, "stable");
  assert.equal(check["continue-on-error"], undefined);
});

test("cargo-about reads the same shipped targets cargo-deny audits, and leaves out what never ships", { skip: globalThis.Bun?.TOML ? false : "needs Bun's TOML parser" }, () => {
  const toml = (path) => globalThis.Bun.TOML.parse(readFileSync(join(root, "src-tauri", path), "utf8"));
  const about = toml("about.toml");
  assert.deepEqual([...about.targets].sort(), [...toml("deny.toml").graph.targets].sort());
  assert.equal(about["ignore-build-dependencies"], true);
  assert.equal(about["ignore-dev-dependencies"], true);
  assert.deepEqual(about.private, { ignore: true });
  assert.match(readFileSync(join(root, "src-tauri", "Cargo.toml"), "utf8"), /^publish = false$/m, "private.ignore leaves out only crates that are not published");
});
