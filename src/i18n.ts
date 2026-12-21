import type { AgentAttentionState, QuotaWindow_Serialize, TaskbarPlacement } from "./bindings";
import { EN_DICT } from "./locales/en.ts";
import { PL_DICT } from "./locales/pl.ts";

export type UiLocale = "pl" | "en";

export interface UiDictionary {
    detected: (count: number) => string;
    settingsAria: string;
    status: Record<AgentAttentionState, string>;
    autostartLabel: string;
    claudeHooksLabel: string;
    autoUpdateLabel: string;
    placementLabel: string;
    placementOptions: Record<TaskbarPlacement, string>;
    waitingForData: string;
    justNow: string;
    updatedSeconds: (seconds: number) => string;
    updatedMinutes: (minutes: number) => string;
    emptyTitle: string;
    emptyDescription: string;
    emptyScanAgain: string;
    emptyScanning: string;
    refreshNowAria: string;
    localFallback: string;
    cachedBadge: string;
    exhaustedBadge: string;
    warningBadge: string;
    resetInPrefix: (label: string) => string;
    resetAtTooltip: (clock: string) => string;
    paceTooltip: (percent: number) => string;
    settingsGroupBehavior: string;
    settingsGroupProviders: string;
    settingsGroupTaskbar: string;
    hiddenEmptyTitle: string;
    hiddenEmptyDescription: string;
    activityOnlyHint: string;
    focusActionHint: (name: string) => string;
    launchActionHint: (name: string) => string;
    settingErrorPrefix: string;
    focusErrorPrefix: string;
    progressAria: (label: string, percentText: string) => string;
    windowLabel: (raw: string) => string;
    resettingLabel: string;
    readyLabel: string;
    resetLabel: (raw: string) => string;
    updateAvailableTitle: (version: string) => string;
    updateInstallBtn: string;
    updateInstalling: string;
    updateCheckBtn: string;
    updateChecking: string;
    updateUpToDate: string;
    updateErrorPrefix: string;
}

export function resolveLocale(backendLocale?: string | null): UiLocale {
    const normalizedBackend = (backendLocale ?? "").trim().toLowerCase();
    if (normalizedBackend === "pl" || normalizedBackend.startsWith("pl-")) {
        return "pl";
    }
    if (normalizedBackend === "en" || normalizedBackend.startsWith("en-")) {
        return "en";
    }
    if (normalizedBackend.length > 0) {
        return "en";
    }
    const navLang = (
        (typeof navigator !== "undefined" &&
            (navigator.languages?.[0] ?? navigator.language)) ||
        "en"
    ).toLowerCase();
    return navLang.startsWith("pl") ? "pl" : "en";
}

export function getDictionary(backendLocale?: string | null): {
    locale: UiLocale;
    t: UiDictionary;
} {
    const locale = resolveLocale(backendLocale);
    return {
        locale,
        t: locale === "pl" ? PL_DICT : EN_DICT,
    };
}

const weeklyDateFormatters: Record<UiLocale, Intl.DateTimeFormat> = {
    en: new Intl.DateTimeFormat("en-US", {
        weekday: "short",
        hour: "2-digit",
        minute: "2-digit",
        hour12: false,
    }),
    pl: new Intl.DateTimeFormat("pl-PL", {
        weekday: "short",
        hour: "2-digit",
        minute: "2-digit",
        hour12: false,
    }),
};

export function formatWindowReset(
    win: Pick<QuotaWindow_Serialize, "kind" | "resetsLabel" | "resetsAtUnix">,
    locale: UiLocale,
    t: UiDictionary,
    nowUnixSecs: number = Math.floor(Date.now() / 1000),
): string {
    if (win.resetsAtUnix !== null && win.resetsAtUnix !== undefined && Number.isFinite(win.resetsAtUnix)) {
        const delta = Math.floor(win.resetsAtUnix - nowUnixSecs);
        if (delta <= 0) {
            return t.resettingLabel;
        }
        if (win.kind === "weekly" && delta >= 86_400) {
            return weeklyDateFormatters[locale].format(new Date(win.resetsAtUnix * 1000));
        }
        const totalMins = Math.floor(delta / 60);
        const hours = Math.floor(totalMins / 60);
        const mins = totalMins % 60;
        return hours > 0 ? `${hours}h ${mins}m` : `${mins}m`;
    }
    return t.resetLabel(win.resetsLabel || t.localFallback);
}

export function formatAge(
    updatedUnixMs: number | null | undefined,
    t: UiDictionary,
    nowMs: number = Date.now(),
): string {
    if (
        updatedUnixMs === null ||
        updatedUnixMs === undefined ||
        !Number.isFinite(updatedUnixMs) ||
        updatedUnixMs <= 0
    ) {
        return t.waitingForData;
    }
    const seconds = Math.max(0, Math.floor((nowMs - updatedUnixMs) / 1000));
    if (seconds < 5) return t.justNow;
    if (seconds < 60) return t.updatedSeconds(seconds);
    return t.updatedMinutes(Math.floor(seconds / 60));
}

const clockOnlyFormatters: Record<UiLocale, Intl.DateTimeFormat> = {
    en: new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit", hour12: false }),
    pl: new Intl.DateTimeFormat("pl-PL", { hour: "2-digit", minute: "2-digit", hour12: false }),
};

export function formatResetClockTime(
    resetsAtUnix: number | null | undefined,
    locale: UiLocale,
    nowUnixSecs: number = Math.floor(Date.now() / 1000),
): string | null {
    if (
        resetsAtUnix === null ||
        resetsAtUnix === undefined ||
        !Number.isFinite(resetsAtUnix) ||
        resetsAtUnix <= nowUnixSecs
    ) {
        return null;
    }
    const date = new Date(resetsAtUnix * 1000);
    if (resetsAtUnix - nowUnixSecs >= 86_400) {
        return weeklyDateFormatters[locale].format(date);
    }
    return clockOnlyFormatters[locale].format(date);
}
