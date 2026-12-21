import test from "node:test";
import assert from "node:assert/strict";

import { clampPercent, formatPercent } from "../src/dom.ts";
import { formatAge, formatResetClockTime, formatWindowReset, getDictionary, resolveLocale } from "../src/i18n.ts";
import { computeWindowPacePercent, providerQuotaSeverity, quotaSeverity } from "../src/quotaStatus.ts";

test("clampPercent bounds numbers to 0..100 and rejects NaN/nullish", () => {
    assert.equal(clampPercent(null), null);
    assert.equal(clampPercent(undefined), null);
    assert.equal(clampPercent(Number.NaN), null);
    assert.equal(clampPercent(-12.5), 0);
    assert.equal(clampPercent(42.4), 42.4);
    assert.equal(clampPercent(145), 100);
});

test("formatPercent formats rounded percentage or placeholder", () => {
    assert.equal(formatPercent(null), "--");
    assert.equal(formatPercent(0), "0%");
    assert.equal(formatPercent(42.6), "43%");
    assert.equal(formatPercent(120), "100%");
});

test("resolveLocale honors Polish and English tags and falls back to en", () => {
    assert.equal(resolveLocale("pl"), "pl");
    assert.equal(resolveLocale("pl-PL"), "pl");
    assert.equal(resolveLocale("en-US"), "en");
    assert.equal(resolveLocale("de-DE"), "en");
});

test("getDictionary returns localized labels and Polish plural forms", () => {
    const pl = getDictionary("pl");
    assert.equal(pl.locale, "pl");
    assert.equal(pl.t.status.needsInput, "Wymaga uwagi");
    assert.equal(pl.t.windowLabel("7d Weekly"), "7d Tyg.");
    assert.equal(pl.t.updatedSeconds(1), "Zaktualizowano 1 sekundę temu");
    assert.equal(pl.t.updatedSeconds(3), "Zaktualizowano 3 sekundy temu");
    assert.equal(pl.t.updatedSeconds(12), "Zaktualizowano 12 sekund temu");
    assert.equal(pl.t.updatedMinutes(2), "Zaktualizowano 2 minuty temu");

    const en = getDictionary("en");
    assert.equal(en.locale, "en");
    assert.equal(en.t.status.needsInput, "Needs input");
    assert.equal(en.t.resetLabel("Mon 10:30"), "Mon 10:30");
});

test("formatWindowReset uses resetsAtUnix with Intl formatting and Resetting state", () => {
    const pl = getDictionary("pl");
    const en = getDictionary("en");
    const now = 1_700_000_000;

    assert.equal(
        formatWindowReset(
            { kind: "short", resetsLabel: "2h 18m", resetsAtUnix: now + 8280 },
            en.locale,
            en.t,
            now,
        ),
        "2h 18m",
    );
    assert.equal(
        formatWindowReset(
            { kind: "short", resetsLabel: "old", resetsAtUnix: now - 10 },
            pl.locale,
            pl.t,
            now,
        ),
        "Resetowanie",
    );

    const weeklyPl = formatWindowReset(
        { kind: "weekly", resetsLabel: "Thu 14:00", resetsAtUnix: now + 200_000 },
        pl.locale,
        pl.t,
        now,
    );
    assert.ok(weeklyPl.length > 0 && !weeklyPl.includes("Thu"));
});

test("quotaSeverity and providerQuotaSeverity detect 80% warning and 100% exhaustion", () => {
    assert.equal(quotaSeverity(null), "normal");
    assert.equal(quotaSeverity(79.9), "normal");
    assert.equal(quotaSeverity(80), "warning");
    assert.equal(quotaSeverity(99.4), "warning");
    assert.equal(quotaSeverity(99.5), "exhausted");
    assert.equal(quotaSeverity(100), "exhausted");

    assert.equal(
        providerQuotaSeverity({
            displayMode: "quota",
            primaryPercent: 18,
            weeklyPercent: 86,
            windows: [],
        }),
        "warning",
    );
    assert.equal(
        providerQuotaSeverity({
            displayMode: "quota",
            primaryPercent: 18,
            weeklyPercent: 40,
            windows: [
                {
                    label: "Partner 7d",
                    kind: "weekly",
                    usedPercent: 100,
                    resetsLabel: "2h",
                    resetsAtUnix: null,
                },
            ],
        }),
        "exhausted",
    );
    assert.equal(
        providerQuotaSeverity({
            displayMode: "activity",
            primaryPercent: 100,
            weeklyPercent: 100,
            windows: [],
        }),
        "normal",
    );
});

test("formatAge returns waitingForData for null/zero/invalid timestamps", () => {
    const { t } = getDictionary("en");
    const now = 1_700_000_000_000;
    assert.equal(formatAge(null, t, now), t.waitingForData);
    assert.equal(formatAge(undefined, t, now), t.waitingForData);
    assert.equal(formatAge(0, t, now), t.waitingForData);
    assert.equal(formatAge(-100, t, now), t.waitingForData);
    assert.equal(formatAge(Number.NaN, t, now), t.waitingForData);
    assert.equal(formatAge(now - 2_000, t, now), t.justNow);
    assert.equal(formatAge(now - 12_000, t, now), t.updatedSeconds(12));
    assert.equal(formatAge(now - 125_000, t, now), t.updatedMinutes(2));
});

test("computeWindowPacePercent computes elapsed ratio for 5h and 7d windows", () => {
    const now = 1_700_000_000;
    assert.equal(computeWindowPacePercent({ kind: "short", resetsAtUnix: null }, now), null);
    assert.equal(computeWindowPacePercent({ kind: "short", resetsAtUnix: now - 10 }, now), null);
    assert.equal(computeWindowPacePercent({ kind: "short", resetsAtUnix: now + 9_000 }, now), 50);
    assert.equal(computeWindowPacePercent({ kind: "short", resetsAtUnix: now + 20_000 }, now), null);
    assert.equal(
        computeWindowPacePercent({ kind: "weekly", resetsAtUnix: now + 3.5 * 86_400 }, now),
        50,
    );
});

test("formatResetClockTime returns HH:MM for near resets and null for expired", () => {
    const now = 1_700_000_000;
    assert.equal(formatResetClockTime(null, "pl", now), null);
    assert.equal(formatResetClockTime(now - 5, "pl", now), null);
    const clock = formatResetClockTime(now + 3600, "pl", now);
    assert.ok(clock && /^\d{2}:\d{2}$/.test(clock));
});
