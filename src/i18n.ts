import type { AgentAttentionState, TaskbarPlacement } from "./bindings";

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
    focusActionHint: (name: string) => string;
    launchActionHint: (name: string) => string;
    settingErrorPrefix: string;
    focusErrorPrefix: string;
    progressAria: (label: string, percentText: string) => string;
    windowLabel: (raw: string) => string;
    resetLabel: (raw: string) => string;
    updateAvailableTitle: (version: string) => string;
    updateInstallBtn: string;
    updateInstalling: string;
    updateCheckBtn: string;
    updateChecking: string;
    updateUpToDate: string;
    updateErrorPrefix: string;
}

const WEEKDAY_PL: Record<string, string> = {
    Mon: "Pon",
    Tue: "Wt",
    Wed: "Śr",
    Thu: "Czw",
    Fri: "Pt",
    Sat: "Sob",
    Sun: "Nd",
};

const EN_DICT: UiDictionary = {
    detected: (count) => `${count} detected`,
    settingsAria: "Toggle QuotaPulse settings",
    status: {
        idle: "Idle",
        working: "Working",
        needsInput: "Needs input",
    },
    autostartLabel: "Start with Windows",
    claudeHooksLabel: "AI agent status & input alerts",
    autoUpdateLabel: "Automatic background updates",
    placementLabel: "Taskbar side",
    placementOptions: {
        auto: "Auto",
        left: "Left",
        beforeTray: "Near tray",
    },
    waitingForData: "Waiting for data",
    justNow: "Just now",
    updatedSeconds: (s) => `Updated ${s}s ago`,
    updatedMinutes: (m) => `Updated ${m}m ago`,
    emptyTitle: "No active AI tools found",
    emptyDescription:
        "Launch or sign in to Claude Code, Antigravity, Gemini CLI, Codex CLI, or Cursor to monitor quotas.",
    emptyScanAgain: "Scan again",
    emptyScanning: "Scanning...",
    refreshNowAria: "Refresh quotas now",
    localFallback: "Local",
    cachedBadge: "Cached",
    focusActionHint: (name) => `Focus ${name} window`,
    launchActionHint: (name) => `Open ${name}`,
    settingErrorPrefix: "Setting update failed",
    focusErrorPrefix: "Unable to focus window",
    progressAria: (label, percentText) => `${label}: ${percentText}`,
    windowLabel: (raw) => raw,
    resetLabel: (raw) => raw,
    updateAvailableTitle: (version) => `Update v${version} ready`,
    updateInstallBtn: "Update",
    updateInstalling: "Installing...",
    updateCheckBtn: "Check updates",
    updateChecking: "Checking...",
    updateUpToDate: "Up to date",
    updateErrorPrefix: "Update failed",
};

const PL_DICT: UiDictionary = {
    detected: (count) => `Wykryto: ${count}`,
    settingsAria: "Otwórz lub zamknij ustawienia QuotaPulse",
    status: {
        idle: "Bezczynny",
        working: "Pracuje",
        needsInput: "Wymaga uwagi",
    },
    autostartLabel: "Uruchamiaj z systemem Windows",
    claudeHooksLabel: "Status i powiadomienia agentów AI",
    autoUpdateLabel: "Automatyczne aktualizacje w tle",
    placementLabel: "Położenie na pasku",
    placementOptions: {
        auto: "Auto",
        left: "Lewa",
        beforeTray: "Przy zegarze",
    },
    waitingForData: "Oczekiwanie na dane",
    justNow: "Przed chwilą",
    updatedSeconds: (s) => `Zaktualizowano ${s} s temu`,
    updatedMinutes: (m) => `Zaktualizowano ${m} min temu`,
    emptyTitle: "Brak wykrytych narzędzi AI",
    emptyDescription:
        "Uruchom lub zaloguj się do Claude Code, Antigravity, Gemini CLI, Codex CLI albo Cursor, aby monitorować limity.",
    emptyScanAgain: "Skanuj ponownie",
    emptyScanning: "Skanowanie...",
    refreshNowAria: "Odśwież limity teraz",
    localFallback: "Lokalny",
    cachedBadge: "Z cache",
    focusActionHint: (name) => `Przejdź do okna ${name}`,
    launchActionHint: (name) => `Uruchom ${name}`,
    settingErrorPrefix: "Nie udało się zapisać ustawienia",
    focusErrorPrefix: "Nie można aktywować okna",
    progressAria: (label, percentText) => `${label}: ${percentText}`,
    windowLabel: (raw) =>
        raw
            .replace(/\b7d Weekly\b/g, "7d Tyg.")
            .replace(/\bWeekly\b/g, "Tyg.")
            .replace(/\bMonthly\b/g, "Mies."),
    resetLabel: (raw) => {
        if (raw === "Local") return "Lokalny";
        if (raw === "Ready") return "Gotowy";
        if (raw === "Resetting") return "Resetowanie";
        return raw.replace(
            /^(Mon|Tue|Wed|Thu|Fri|Sat|Sun)\b/,
            (day) => WEEKDAY_PL[day] ?? day,
        );
    },
    updateAvailableTitle: (version) => `Aktualizacja v${version}`,
    updateInstallBtn: "Aktualizuj",
    updateInstalling: "Instalacja...",
    updateCheckBtn: "Sprawdź aktualizacje",
    updateChecking: "Sprawdzanie...",
    updateUpToDate: "Aktualna wersja",
    updateErrorPrefix: "Błąd aktualizacji",
};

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
