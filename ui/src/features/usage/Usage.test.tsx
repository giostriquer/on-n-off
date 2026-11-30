import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createMainWindowQueryClient } from "$lib/queryClients";
import { makeWindow } from "$lib/usageFormat";
import type { UsageSummary } from "$lib/usageTypes";
import { Usage } from "./Usage";
import { UsageFocusReads } from "./usageFocusReads";

const usageSummary = vi.hoisted(() => vi.fn());
const focusHandlers = vi.hoisted(() => new Set<() => void>());
const onMainWindowFocused = vi.hoisted(() =>
  vi.fn((handler: () => void) => {
    focusHandlers.add(handler);
    return Promise.resolve(() => {
      focusHandlers.delete(handler);
    });
  }),
);

vi.mock("$lib/api", () => ({ usageSummary, onMainWindowFocused }));
vi.mock("./LazyUsageChart", () => ({
  LazyUsageChart: ({
    sinceDay,
    untilDay,
    sinceTime,
    untilTime,
  }: {
    sinceDay: string;
    untilDay: string;
    sinceTime?: string;
    untilTime?: string;
  }) => (
    <section
      aria-label={`Usage chart ${sinceDay} to ${untilDay}`}
      data-since-time={sinceTime}
      data-until-time={untilTime}
    >
      Chart
    </section>
  ),
  preloadUsageChart: vi.fn(() => Promise.resolve()),
}));

type Deferred<T> = {
  promise: Promise<T>;
  resolve: (value: T) => void;
  reject: (reason: unknown) => void;
};

function deferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((resolvePromise, rejectPromise) => {
    resolve = resolvePromise;
    reject = rejectPromise;
  });
  return { promise, resolve, reject };
}

function summary({
  sinceDay = "2026-07-17",
  untilDay = "2026-08-15",
  costUsd = 12.5,
}: {
  sinceDay?: string;
  untilDay?: string;
  costUsd?: number;
} = {}): UsageSummary {
  return {
    readAt: "2026-08-15T12:00:00.000Z",
    timeZone: "America/Sao_Paulo",
    sinceDay,
    untilDay,
    buckets: [
      {
        day: sinceDay,
        provider: "codex",
        model: "gpt-5.6-sol",
        totals: {
          uncachedInputTokens: 100,
          cachedInputTokens: 200,
          cacheCreationTokens: 10,
          outputTokens: 20,
          reasoningTokens: 5,
        },
        costUsd,
        cacheSavingsUsd: 25,
        costSource: "modelPriced",
        records: 2,
        unpricedRecords: 0,
        sessions: 1,
      },
    ],
    sources: [
      {
        provider: "codex",
        status: "ok",
        scannedFiles: 1,
        skippedFiles: 0,
        malformedRecords: 0,
        distinctSessions: 1,
        resolvedPath: "C:/fixture/.codex/sessions",
      },
      {
        provider: "claude",
        status: "missing",
        scannedFiles: 0,
        skippedFiles: 0,
        malformedRecords: 0,
        distinctSessions: 0,
        resolvedPath: "C:/fixture/.claude/projects",
      },
    ],
    pricing: {
      status: "fresh",
      source: "fixture",
      knownModels: 1,
    },
    scanDurationMs: 25,
    cacheHit: false,
  };
}

function renderUsage(
  client = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: Number.POSITIVE_INFINITY } },
  }),
) {
  return render(
    <QueryClientProvider client={client}>
      <UsageFocusReads />
      <Usage />
    </QueryClientProvider>,
  );
}

function expectTotal(value: string) {
  expect(within(screen.getByRole("region", { name: "Usage totals" })).getAllByText(value).length).toBeGreaterThan(0);
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-08-15T15:00:00.000Z"));
  usageSummary.mockReset();
  focusHandlers.clear();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("Usage providers", () => {
  it("gives every provider Usage reads a row in its colour, even one that reported nothing", async () => {
    usageSummary.mockResolvedValue(summary());
    renderUsage();
    const totals = await screen.findByRole("region", { name: "Usage totals" });

    const bar = (label: string) => {
      const name = within(totals).getAllByText(label).find((element) => element.tagName === "SPAN") as HTMLElement;
      return (name.parentElement!.parentElement!.querySelector(".h-full") as HTMLElement).style.background;
    };
    const names = within(totals).getAllByText(/^(Claude|Codex|Antigravity|Cursor|Muse)$/).filter((element) => element.tagName === "SPAN");
    expect(names.map((element) => element.textContent)).toEqual(["Codex", "Claude", "Antigravity", "Muse"]);
    expect(bar("Claude")).toBe("rgb(217, 119, 87)");
    expect(bar("Codex")).toBe("var(--silkscreen)");
    expect(bar("Antigravity")).toBe("rgb(49, 134, 255)");
    expect(bar("Muse")).toBe("rgb(0, 130, 251)");
  });

  it("names the providers whose transcripts it looked for when it found none", async () => {
    const empty = summary();
    usageSummary.mockResolvedValue({ ...empty, buckets: [], sources: empty.sources.map((source) => ({ ...source, status: "missing" as const })) });
    renderUsage();

    expect(await screen.findByText("No Claude, Codex, Antigravity or Muse session transcripts found on this machine.")).toBeInTheDocument();
  });
});

describe("Usage when the window shows again", () => {
  const showWindow = () => document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
  const focusMainWindow = () => {
    for (const handler of focusHandlers) handler();
  };

  it.each([
    ["the webview becomes visible", showWindow],
    ["the on-n-off window gains focus", focusMainWindow],
  ])("reads again, unforced, when %s once the shown totals are older than the stale time", async (_, reveal) => {
    usageSummary.mockResolvedValueOnce(summary()).mockResolvedValueOnce(summary({ costUsd: 20 }));
    renderUsage(createMainWindowQueryClient());
    await screen.findByRole("region", { name: "Usage totals" });
    expectTotal("$12.50");

    vi.setSystemTime(new Date("2026-08-15T15:00:29.000Z"));
    await act(async () => reveal());
    expect(usageSummary).toHaveBeenCalledTimes(1);

    vi.setSystemTime(new Date("2026-08-15T15:00:31.000Z"));
    await act(async () => reveal());

    await waitFor(() => expectTotal("$20.00"));
    expect(usageSummary).toHaveBeenCalledTimes(2);
    expect(usageSummary.mock.calls.map(([input]) => input.force)).toEqual([false, false]);
  });
});

describe("Usage refresh", () => {
  const spanDays = ({ sinceDay, untilDay }: { sinceDay: string; untilDay: string }) =>
    (Date.parse(untilDay) - Date.parse(sinceDay)) / 86_400_000 + 1;
  const reads = () => usageSummary.mock.calls.map(([input]) => [spanDays(input), input.force]);
  const settled = () =>
    waitFor(() => expect(screen.getByTestId("usage-screen")).toHaveAttribute("aria-busy", "false"));

  it("reads forced on every press, even after the screen remounts, and leaves the next read unforced", async () => {
    usageSummary.mockResolvedValue(summary());
    const client = createMainWindowQueryClient();
    const first = renderUsage(client);
    await screen.findByRole("region", { name: "Usage totals" });
    fireEvent.click(screen.getByRole("button", { name: "Refresh usage" }));
    await waitFor(() => expect(reads()).toEqual([[30, false], [30, true]]));
    await settled();
    first.unmount();

    renderUsage(client);
    await screen.findByRole("region", { name: "Usage totals" });
    fireEvent.click(screen.getByRole("button", { name: "Refresh usage" }));
    await act(async () => undefined);
    await settled();
    fireEvent.click(screen.getByRole("button", { name: "7 days" }));
    await settled();

    expect(reads()).toEqual([[30, false], [30, true], [30, true], [7, false]]);
  });

  it("refreshes the window on screen, not the 30 days the screen opened on", async () => {
    usageSummary.mockImplementation((input: { sinceDay: string; untilDay: string; force: boolean }) =>
      Promise.resolve(summary({ costUsd: input.force ? 77 : spanDays(input) })),
    );
    renderUsage(createMainWindowQueryClient());
    await screen.findByRole("region", { name: "Usage totals" });
    fireEvent.click(screen.getByRole("button", { name: "7 days" }));
    await settled();
    await waitFor(() => expectTotal("$7.00"));

    fireEvent.click(screen.getByRole("button", { name: "Refresh usage" }));
    await act(async () => undefined);
    await settled();

    expect(reads()).toEqual([[30, false], [7, false], [7, true]]);
    await waitFor(() => expectTotal("$77.00"));
    const week = makeWindow(7);
    expect(screen.getByRole("region", { name: `Usage chart ${week.sinceDay} to ${week.untilDay}` })).toBeInTheDocument();
  });
});

describe("Usage loading continuity", () => {
  it("keeps the displayed totals and chart bounds while a different window loads", async () => {
    const first = deferred<UsageSummary>();
    const next = deferred<UsageSummary>();
    usageSummary.mockImplementationOnce(() => first.promise).mockImplementationOnce(() => next.promise);
    renderUsage();

    await act(async () => first.resolve(summary()));
    await screen.findByRole("region", { name: "Usage totals" });
    expectTotal("$12.50");
    expect(screen.getByRole("region", { name: "Usage chart 2026-07-17 to 2026-08-15" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "90 days" }));

    expectTotal("$12.50");
    expect(screen.getByRole("region", { name: "Usage chart 2026-07-17 to 2026-08-15" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Updating to May 18 to Aug 15");
    expect(screen.getByTestId("usage-screen")).toHaveAttribute("aria-busy", "true");

    await act(async () =>
      next.resolve(summary({ sinceDay: "2026-05-18", untilDay: "2026-08-15", costUsd: 99 })),
    );
    await waitFor(() => expectTotal("$99.00"));
    expect(screen.getByRole("region", { name: "Usage chart 2026-05-18 to 2026-08-15" })).toBeInTheDocument();
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("a failed window change keeps the last complete body with the error", async () => {
    const first = deferred<UsageSummary>();
    const next = deferred<UsageSummary>();
    usageSummary.mockImplementationOnce(() => first.promise).mockImplementationOnce(() => next.promise);
    renderUsage();

    await act(async () => first.resolve(summary()));
    await screen.findByRole("region", { name: "Usage totals" });
    fireEvent.click(screen.getByRole("button", { name: "90 days" }));
    await act(async () => next.reject(new Error("fixture window failed")));

    expect(await screen.findByText(/fixture window failed/i)).toBeInTheDocument();
    expectTotal("$12.50");
    expect(screen.getByRole("region", { name: "Token metrics" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Usage chart 2026-07-17 to 2026-08-15" })).toBeInTheDocument();
    expect(screen.getByTestId("usage-screen")).toHaveAttribute("aria-busy", "false");
  });

  it("keeps the current body during a forced refresh", async () => {
    const first = deferred<UsageSummary>();
    const refreshed = deferred<UsageSummary>();
    usageSummary.mockImplementationOnce(() => first.promise).mockImplementationOnce(() => refreshed.promise);
    renderUsage();

    await act(async () => first.resolve(summary()));
    await screen.findByRole("region", { name: "Usage totals" });
    expectTotal("$12.50");

    fireEvent.click(screen.getByRole("button", { name: "Refresh usage" }));

    expectTotal("$12.50");
    expect(await screen.findByRole("status")).toHaveTextContent("Refreshing Jul 17 to Aug 15");
    expectTotal("$12.50");
    expect(screen.getByRole("region", { name: "Token metrics" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Usage chart 2026-07-17 to 2026-08-15" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Refresh usage" })).toBeDisabled();
    await waitFor(() => expect(usageSummary.mock.calls[1]?.[0]).toMatchObject({ force: true }));

    await act(async () => refreshed.resolve(summary({ costUsd: 13.5 })));
    await waitFor(() => expectTotal("$13.50"));
  });

  it("keeps the last complete body and shows an error when refresh fails", async () => {
    const first = deferred<UsageSummary>();
    const refreshed = deferred<UsageSummary>();
    usageSummary.mockImplementationOnce(() => first.promise).mockImplementationOnce(() => refreshed.promise);
    renderUsage();

    await act(async () => first.resolve(summary()));
    await screen.findByRole("region", { name: "Usage totals" });
    expectTotal("$12.50");
    fireEvent.click(screen.getByRole("button", { name: "Refresh usage" }));
    await act(async () => refreshed.reject(new Error("fixture refresh failed")));

    expect(await screen.findByText(/fixture refresh failed/i)).toBeInTheDocument();
    expectTotal("$12.50");
    expect(screen.getByRole("region", { name: "Usage chart 2026-07-17 to 2026-08-15" })).toBeInTheDocument();
  });

  it("keeps the exact hourly request bounds when a cached window is revisited after the minute changes", async () => {
    vi.setSystemTime(new Date("2026-08-15T15:00:59.900Z"));
    const secondHourly = deferred<UsageSummary>();
    let hourlyCalls = 0;
    usageSummary.mockImplementation((input: { resolution: "day" | "hour" }) => {
      if (input.resolution === "hour") {
        hourlyCalls += 1;
        return hourlyCalls === 1
          ? Promise.resolve(summary({ sinceDay: "2026-08-14", untilDay: "2026-08-15" }))
          : secondHourly.promise;
      }
      return Promise.resolve(summary());
    });
    renderUsage();

    await screen.findByRole("region", { name: "Usage totals" });
    fireEvent.click(screen.getByRole("button", { name: "Past 24h" }));
    const firstHourlyChart = await screen.findByRole("region", {
      name: "Usage chart 2026-08-14 to 2026-08-15",
    });
    expect(firstHourlyChart).toHaveAttribute("data-since-time", "2026-08-14T15:00:00.000Z");
    expect(firstHourlyChart).toHaveAttribute("data-until-time", "2026-08-15T15:00:00.000Z");

    vi.setSystemTime(new Date("2026-08-15T15:01:00.100Z"));
    fireEvent.click(screen.getByRole("button", { name: "30 days" }));
    await screen.findByRole("region", { name: "Usage chart 2026-07-17 to 2026-08-15" });
    fireEvent.click(screen.getByRole("button", { name: "Past 24h" }));

    const revisitedChart = screen.getByRole("region", {
      name: "Usage chart 2026-08-14 to 2026-08-15",
    });
    expect(revisitedChart).toHaveAttribute("data-since-time", "2026-08-14T15:00:00.000Z");
    expect(revisitedChart).toHaveAttribute("data-until-time", "2026-08-15T15:00:00.000Z");
  });
});

function twoDaySummary(): UsageSummary {
  const bucket = (day: string, provider: "claude" | "codex", model: string, costUsd: number) => ({
    day,
    provider,
    model,
    totals: {
      uncachedInputTokens: 100,
      cachedInputTokens: 0,
      cacheCreationTokens: 0,
      outputTokens: 20,
      reasoningTokens: 0,
    },
    costUsd,
    cacheSavingsUsd: 0,
    costSource: "modelPriced" as const,
    records: 1,
    unpricedRecords: 0,
    sessions: 1,
  });
  return {
    ...summary(),
    sinceDay: "2026-08-14",
    untilDay: "2026-08-15",
    buckets: [
      bucket("2026-08-14", "codex", "gpt-5.6-sol", 1),
      bucket("2026-08-15", "codex", "gpt-5.6-sol", 3),
      bucket("2026-08-15", "claude", "claude-fable-5", 1),
    ],
  };
}

describe("Usage day breakdown", () => {
  it("lists days newest first and opens one into its models", async () => {
    usageSummary.mockResolvedValue(twoDaySummary());
    renderUsage();
    await screen.findByRole("region", { name: "Usage totals" });

    fireEvent.click(screen.getByRole("button", { name: "Day" }));
    const rows = screen.getAllByRole("button", { expanded: false }).filter((row) => /Aug 1[45]/.test(row.textContent ?? ""));
    expect(rows.map((row) => row.textContent?.slice(0, 6))).toEqual(["Aug 15", "Aug 14"]);

    fireEvent.click(rows[0]);

    const open = screen.getByRole("button", { expanded: true });
    const models = document.getElementById(open.getAttribute("aria-controls") ?? "");
    expect(models).not.toBeNull();
    expect(within(models as HTMLElement).getByText("gpt-5.6-sol")).toBeTruthy();
    expect(within(models as HTMLElement).getByText("claude-fable-5")).toBeTruthy();
    expect(rows[0].textContent).toContain("80.0%");
    expect(within(models as HTMLElement).getByText("60.0%")).toBeTruthy();
    expect(within(models as HTMLElement).getByText("20.0%")).toBeTruthy();
  });
});

describe("Usage prices", () => {
  it("shows a model without a public price as unpriced rather than as free", async () => {
    const base = twoDaySummary();
    usageSummary.mockResolvedValue({
      ...base,
      buckets: [
        ...base.buckets,
        {
          ...base.buckets[0],
          day: "2026-08-15",
          model: "codex-auto-review",
          costUsd: 0,
          costSource: "unpriced" as const,
          records: 3,
          unpricedRecords: 3,
        },
      ],
    });
    renderUsage();
    const totals = await screen.findByRole("region", { name: "Usage totals" });

    expect(within(totals).getByText("if billed at full API rate · 1 model has no price yet")).toBeTruthy();
    const modelRow = (name: string, scope: HTMLElement = document.body) =>
      within(scope).getByText(name).closest("div")?.parentElement as HTMLElement;
    const row = modelRow("codex-auto-review");
    expect(within(row).getByText("unpriced")).toBeTruthy();
    expect(within(row).queryByText("$0.00")).toBeNull();
    const priced = modelRow("gpt-5.6-sol");
    expect(within(priced).getByText("$4.00")).toBeTruthy();
    expect(within(priced).queryByText("unpriced")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Day" }));
    fireEvent.click(screen.getAllByRole("button", { expanded: false }).find((day) => /Aug 15/.test(day.textContent ?? "")) as HTMLElement);
    const models = document.getElementById(screen.getByRole("button", { expanded: true }).getAttribute("aria-controls") ?? "") as HTMLElement;
    expect(within(modelRow("codex-auto-review", models)).getByText("unpriced")).toBeTruthy();
    const pricedDayRow = modelRow("gpt-5.6-sol", models);
    expect(within(pricedDayRow).getByText("$3.00")).toBeTruthy();
    expect(within(pricedDayRow).queryByText("unpriced")).toBeNull();
  });

  it("shows a provider whose every model lacks a price as unpriced", async () => {
    const base = twoDaySummary();
    const claudeOnly = base.buckets.filter((bucket) => bucket.provider === "claude");
    usageSummary.mockResolvedValue({
      ...base,
      buckets: [
        ...claudeOnly,
        { ...base.buckets[0], model: "codex-auto-review", costUsd: 0, costSource: "unpriced" as const, records: 2, unpricedRecords: 2 },
      ],
    });
    renderUsage();
    const totals = await screen.findByRole("region", { name: "Usage totals" });

    const providerRow = (label: string) =>
      within(totals)
        .getAllByText(label)
        .find((element) => element.tagName === "SPAN")?.parentElement as HTMLElement;
    expect(within(providerRow("Codex")).getByText("unpriced")).toBeTruthy();
    expect(within(providerRow("Codex")).queryByText("$0.00")).toBeNull();
    expect(within(providerRow("Claude")).getByText("$1.00")).toBeTruthy();
  });
});
