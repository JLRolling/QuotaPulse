import test from "node:test";
import assert from "node:assert/strict";

import { clampPercent, formatPercent } from "../src/dom.ts";
import { getDictionary, resolveLocale } from "../src/i18n.ts";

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

test("getDictionary returns localized labels and weekday formatting", () => {
    const pl = getDictionary("pl");
    assert.equal(pl.locale, "pl");
    assert.equal(pl.t.status.needsInput, "Wymaga uwagi");
    assert.equal(pl.t.windowLabel("7d Weekly"), "7d Tyg.");
    assert.equal(pl.t.resetLabel("Mon 10:30"), "Pon 10:30");

    const en = getDictionary("en");
    assert.equal(en.locale, "en");
    assert.equal(en.t.status.needsInput, "Needs input");
    assert.equal(en.t.resetLabel("Mon 10:30"), "Mon 10:30");
});
