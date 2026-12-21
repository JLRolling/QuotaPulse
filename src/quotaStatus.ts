import type { ProviderSnapshot_Serialize } from "./bindings";

export type QuotaSeverity = "normal" | "warning" | "exhausted";

export const QUOTA_WARNING_THRESHOLD_PCT = 80.0;
export const QUOTA_EXHAUSTED_THRESHOLD_PCT = 99.5;

export function quotaSeverity(usedPercent: number | null | undefined): QuotaSeverity {
    if (usedPercent === null || usedPercent === undefined || !Number.isFinite(usedPercent)) {
        return "normal";
    }
    if (usedPercent >= QUOTA_EXHAUSTED_THRESHOLD_PCT) {
        return "exhausted";
    }
    if (usedPercent >= QUOTA_WARNING_THRESHOLD_PCT) {
        return "warning";
    }
    return "normal";
}

function severityRank(severity: QuotaSeverity): number {
    switch (severity) {
        case "exhausted":
            return 2;
        case "warning":
            return 1;
        default:
            return 0;
    }
}

export function providerQuotaSeverity(
    provider: Pick<
        ProviderSnapshot_Serialize,
        "displayMode" | "primaryPercent" | "weeklyPercent" | "windows"
    >,
): QuotaSeverity {
    if (provider.displayMode === "activity") {
        return "normal";
    }
    let best: QuotaSeverity = quotaSeverity(provider.primaryPercent);
    const weekly = quotaSeverity(provider.weeklyPercent);
    if (severityRank(weekly) > severityRank(best)) best = weekly;

    for (const win of provider.windows) {
        const winSev = quotaSeverity(win.usedPercent);
        if (severityRank(winSev) > severityRank(best)) best = winSev;
    }
    return best;
}

const SHORT_WINDOW_SECS = 5 * 3600;
const WEEKLY_WINDOW_SECS = 7 * 86_400;

/**
 * Returns the elapsed percentage (0.1..99.9) of a rolling 5h/7d window for rendering a pace marker.
 */
export function computeWindowPacePercent(
    win: { kind: "short" | "weekly"; resetsAtUnix: number | null | undefined },
    nowUnixSecs: number = Math.floor(Date.now() / 1000),
): number | null {
    if (
        win.resetsAtUnix === null ||
        win.resetsAtUnix === undefined ||
        !Number.isFinite(win.resetsAtUnix)
    ) {
        return null;
    }
    const duration = win.kind === "short" ? SHORT_WINDOW_SECS : WEEKLY_WINDOW_SECS;
    const remaining = win.resetsAtUnix - nowUnixSecs;
    if (remaining <= 0 || remaining >= duration) {
        return null;
    }
    const elapsedPct = ((duration - remaining) / duration) * 100;
    return Math.round(elapsedPct * 10) / 10;
}
