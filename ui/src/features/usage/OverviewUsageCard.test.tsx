import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMainWindowQueryClient } from "$lib/queryClients";
import type { UsageSummary } from "$lib/usageTypes";
import { OverviewUsageCard } from "./OverviewUsageCard";
import { Usage } from "./Usage";
import { UsageFocusReads } from "./usageFocusReads";

const usageSummary = vi.hoisted(() => vi.fn((_input?: { force: boolean }) => new Promise(() => undefined)));
const preloadUsageChart = vi.hoisted(() => vi.fn(() => Promise.resolve()));
const renderUsageChart = vi.hoisted(() => vi.fn((_props: unknown) => null));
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
vi.mock("@tanstack/react-router", () => ({
  Link: ({ children, to, ...props }: React.ComponentProps<"a"> & { to: string }) => (
    <a href={to} {...props}>
      {children}
    </a>
  ),
}));
vi.mock("./LazyUsageChart", () => ({
  LazyUsageChart: (props: unknown) => renderUsageChart(props),
  preloadUsageChart,
}));

beforeEach(() => {
  Object.defineProperty(performance, "mark", { configurable: true, value: vi.fn() });
  usageSummary.mockReset();
  usageSummary.mockImplementation(() => new Promise(() => undefined));
  preloadUsageChart.mockClear();
  renderUsageChart.mockClear();
  focusHandlers.clear();
});

const missingSummary: UsageSummary = {
  readAt: "2026-08-15T12:00:00.000Z",
  timeZone: "America/Sao_Paulo",
  sinceDay: "2026-07-17",
  untilDay: "2026-08-15",
  buckets: [],
  sources: [
    {
      provider: "codex",
      status: "missing",
      scannedFiles: 0,
      skippedFiles: 0,
      malformedRecords: 0,
      distinctSessions: 0,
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
  pricing: { status: "fresh", source: "fixture", knownModels: 0 },
  scanDurationMs: 5,
  cacheHit: false,
};

const availableSummary: UsageSummary = {
  ...missingSummary,
  sources: missingSummary.sources.map((source) => ({ ...source, status: "ok" })),
};

const modelSummary: UsageSummary = {
  ...availableSummary,
  buckets: [
    {
      day: "2026-08-15",
      provider: "codex",
      model: "gpt-5.6-sol",
      totals: { uncachedInputTokens: 100, cachedInputTokens: 0, cacheCreationTokens: 0, outputTokens: 50, reasoningTokens: 0 },
      costUsd: 1,
      cacheSavingsUsd: 0,
      costSource: "modelPriced",
      records: 1,
      unpricedRecords: 0,
      sessions: 1,
    },
    {
      day: "2026-08-15",
      provider: "claude",
      model: "claude-fable-5",
      totals: { uncachedInputTokens: 100, cachedInputTokens: 0, cacheCreationTokens: 0, outputTokens: 50, reasoningTokens: 0 },
      costUsd: 1,
      cacheSavingsUsd: 0,
      costSource: "modelPriced",
      records: 1,
      unpricedRecords: 0,
      sessions: 1,
    },
  ],
};

describe("OverviewUsageCard", () => {
  it("labels model rows with the provider logo instead of a text tag", async () => {
    usageSummary.mockResolvedValue(modelSummary);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <div data-agent="codex">
          <OverviewUsageCard />
        </div>
      </QueryClientProvider>,
    );

    const codexRow = (await screen.findByText("gpt-5.6-sol")).closest("div");
    const claudeRow = screen.getByText("claude-fable-5").closest("div");
    expect(codexRow?.querySelector("svg title")?.textContent).toBe("Codex");
    expect(claudeRow?.querySelector("svg title")?.textContent).toBe("Claude");
    const textTags = (row: Element | null | undefined) =>
      [...(row?.querySelectorAll("span") ?? [])].filter((span) => /^(Codex|Claude)$/.test(span.textContent ?? ""));
    expect(textTags(codexRow)).toHaveLength(0);
    expect(textTags(claudeRow)).toHaveLength(0);
  });

  it("waits for the selected provider before scanning transcripts", async () => {
    usageSummary.mockClear();
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const view = render(
      <QueryClientProvider client={client}>
        <OverviewUsageCard ready={false} />
      </QueryClientProvider>,
    );

    await Promise.resolve();
    expect(usageSummary).not.toHaveBeenCalled();
    expect(performance.mark).not.toHaveBeenCalledWith("on-n-off:usage-start");

    view.rerender(
      <QueryClientProvider client={client}>
        <OverviewUsageCard ready />
      </QueryClientProvider>,
    );
    await waitFor(() => expect(usageSummary).toHaveBeenCalledTimes(1));
    expect(performance.mark).toHaveBeenCalledWith("on-n-off:usage-start");
  });

  it("preloads the chart when the Usage link receives intent", () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <OverviewUsageCard ready={false} />
      </QueryClientProvider>,
    );

    const link = screen.getByRole("link", { name: "Open usage" });
    fireEvent.mouseEnter(link);
    fireEvent.focus(link);
    expect(preloadUsageChart).toHaveBeenCalledTimes(2);
  });

  it("preloads the chart from the missing-transcripts Usage link", async () => {
    usageSummary.mockResolvedValue(missingSummary);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <OverviewUsageCard />
      </QueryClientProvider>,
    );

    await waitFor(() => expect(screen.getAllByRole("link", { name: "Open usage" })).toHaveLength(2));
    expect(screen.getByText(/No Claude, Codex, Antigravity or Muse session transcripts found on this machine\./).textContent).toBe(
      "No Claude, Codex, Antigravity or Muse session transcripts found on this machine. Open usage",
    );
    const links = screen.getAllByRole("link", { name: "Open usage" });
    fireEvent.mouseEnter(links[1]!);
    fireEvent.focus(links[1]!);
    expect(preloadUsageChart).toHaveBeenCalledTimes(2);
  });

  it("does not rerender the settled chart when only the provider parent changes", async () => {
    usageSummary.mockResolvedValue(availableSummary);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const card = (agent: string) => (
      <QueryClientProvider client={client}>
        <div data-agent={agent}>
          <OverviewUsageCard />
        </div>
      </QueryClientProvider>
    );
    const view = render(card("codex"));

    await waitFor(() => expect(renderUsageChart).toHaveBeenCalledTimes(1));
    view.rerender(card("claude"));

    expect(renderUsageChart).toHaveBeenCalledTimes(1);
  });

  it("shows a model without a price as unpriced and says so under the total", async () => {
    usageSummary.mockResolvedValue({
      ...modelSummary,
      buckets: [
        ...modelSummary.buckets,
        { ...modelSummary.buckets[0], model: "codex-auto-review", costUsd: 0, costSource: "unpriced", records: 2, unpricedRecords: 2 },
      ],
    });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <OverviewUsageCard />
      </QueryClientProvider>,
    );

    const unpricedRow = (await screen.findByText("codex-auto-review")).closest("div") as HTMLElement;
    expect(unpricedRow.textContent).toContain("unpriced");
    expect(unpricedRow.textContent).not.toContain("$0.00");
    const pricedRow = screen.getByText("gpt-5.6-sol").closest("div") as HTMLElement;
    expect(pricedRow.textContent).toContain("$1.00");
    expect(pricedRow.textContent).not.toContain("unpriced");
    expect(screen.getByText("if billed at full API rate · 1 model has no price yet")).toBeTruthy();
  });

  it("shows what a Refresh of the same 30 days on the Usage screen read, without reading again", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    try {
      vi.setSystemTime(new Date("2026-08-15T15:00:00.000Z"));
      usageSummary.mockResolvedValueOnce(modelSummary).mockResolvedValueOnce({
        ...modelSummary,
        buckets: [{ ...modelSummary.buckets[0]!, model: "gpt-5.7-sol" }],
      });
      const client = createMainWindowQueryClient();
      const usage = render(
        <QueryClientProvider client={client}>
          <Usage />
        </QueryClientProvider>,
      );
      await screen.findByRole("region", { name: "Usage totals" });
      fireEvent.click(screen.getByRole("button", { name: "Refresh usage" }));
      await waitFor(() => expect(usageSummary.mock.calls.map(([input]) => input?.force)).toEqual([false, true]));
      await waitFor(() => expect(screen.getByTestId("usage-screen")).toHaveAttribute("aria-busy", "false"));
      usage.unmount();

      render(
        <QueryClientProvider client={client}>
          <OverviewUsageCard />
        </QueryClientProvider>,
      );

      expect(await screen.findByText("gpt-5.7-sol")).toBeTruthy();
      expect(screen.queryByText("gpt-5.6-sol")).toBeNull();
      expect(usageSummary).toHaveBeenCalledTimes(2);
    } finally {
      vi.useRealTimers();
    }
  });

  it.each([
    ["the webview becomes visible", () => document.dispatchEvent(new Event("visibilitychange", { bubbles: true }))],
    [
      "the on-n-off window gains focus",
      () => {
        for (const handler of focusHandlers) handler();
      },
    ],
  ])("reads again, unforced, when %s once its figures are older than the stale time", async (_, reveal) => {
    vi.useFakeTimers({ toFake: ["Date"] });
    try {
      vi.setSystemTime(new Date("2026-08-15T15:00:00.000Z"));
      usageSummary.mockResolvedValueOnce(modelSummary).mockResolvedValueOnce({
        ...modelSummary,
        buckets: [{ ...modelSummary.buckets[0]!, model: "gpt-5.7-sol" }],
      });
      render(
        <QueryClientProvider client={createMainWindowQueryClient()}>
          <UsageFocusReads />
          <OverviewUsageCard />
        </QueryClientProvider>,
      );
      await screen.findByText("gpt-5.6-sol");

      vi.setSystemTime(new Date("2026-08-15T15:00:29.000Z"));
      await act(async () => reveal());
      expect(usageSummary).toHaveBeenCalledTimes(1);

      vi.setSystemTime(new Date("2026-08-15T15:00:31.000Z"));
      await act(async () => reveal());

      expect(await screen.findByText("gpt-5.7-sol")).toBeTruthy();
      expect(usageSummary).toHaveBeenCalledTimes(2);
      expect(usageSummary.mock.calls.map(([input]) => input?.force)).toEqual([false, false]);
    } finally {
      vi.useRealTimers();
    }
  });
});
