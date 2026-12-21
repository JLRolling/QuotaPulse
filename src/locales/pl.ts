import type { UiDictionary } from "../i18n";

const plRules = new Intl.PluralRules("pl");

function pluralMinutes(m: number): string {
    const form = plRules.select(m);
    if (form === "one") return "minutę";
    if (form === "few") return "minuty";
    return "minut";
}

function pluralSeconds(s: number): string {
    const form = plRules.select(s);
    if (form === "one") return "sekundę";
    if (form === "few") return "sekundy";
    return "sekund";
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

export const PL_DICT: UiDictionary = {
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
    updatedSeconds: (s) => `Zaktualizowano ${s} ${pluralSeconds(s)} temu`,
    updatedMinutes: (m) => `Zaktualizowano ${m} ${pluralMinutes(m)} temu`,
    emptyTitle: "Brak wykrytych narzędzi AI",
    emptyDescription:
        "Uruchom lub zaloguj się do Claude Code, Antigravity, Gemini CLI, Codex CLI, Cursor albo Ollama, aby monitorować status i limity.",
    emptyScanAgain: "Skanuj ponownie",
    emptyScanning: "Skanowanie...",
    refreshNowAria: "Odśwież limity teraz",
    localFallback: "Lokalny",
    cachedBadge: "Z cache",
    exhaustedBadge: "Wyczerpany",
    warningBadge: "Blisko limitu",
    resetInPrefix: (label) => `Reset ${label}`,
    resetAtTooltip: (clock) => `Reset o ${clock}`,
    paceTooltip: (percent) => `Równe tempo: ${Math.round(percent)}%`,
    settingsGroupBehavior: "Zachowanie",
    settingsGroupProviders: "Widoczne narzędzia",
    settingsGroupTaskbar: "Pasek i wersja",
    hiddenEmptyTitle: "Wszystkie narzędzia są ukryte",
    hiddenEmptyDescription: "Włącz wybrane narzędzia w ustawieniach, aby pokazać je na pasku i we flyoucie.",
    activityOnlyHint: "Tylko status aktywności",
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
    resettingLabel: "Resetowanie",
    readyLabel: "Gotowy",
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
