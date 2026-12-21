import { commands } from "../bindings";
import type {
    AppSnapshot_Serialize,
    ProviderSnapshot_Serialize,
    QuotaWindow_Serialize,
    TaskbarPlacement,
    UpdateInfo,
} from "../bindings";
import { clampPercent, formatPercent, h, svgIcon } from "../dom";
import {
    formatAge,
    formatResetClockTime,
    formatWindowReset,
    type UiDictionary,
    type UiLocale,
} from "../i18n.ts";
export { formatAge };
import {
    arrowUpRightIconMarkup,
    emptyStateIconMarkup,
    gearIconMarkup,
    providerIconMarkup,
    refreshIconMarkup,
} from "../icons.ts";
import {
    computeWindowPacePercent,
    providerQuotaSeverity,
    quotaSeverity,
    type QuotaSeverity,
} from "../quotaStatus.ts";
import {
    reconcileChildren,
    setAttrIfChanged,
    setClassIfChanged,
    setTextIfChanged,
} from "./reconcile.ts";
import { flyoutState } from "./state.ts";

interface RenderCallbacks {
    t: UiDictionary;
    onApplySnapshot: (snap: AppSnapshot_Serialize) => void;
    onRender: () => void;
}

const providerBindings = new WeakMap<
    HTMLElement,
    { provider: ProviderSnapshot_Serialize; t: UiDictionary; onRender: () => void }
>();
const checkboxHandlers = new WeakMap<HTMLInputElement, (enabled: boolean) => void>();
const placementHandlers = new WeakMap<HTMLButtonElement, () => void>();
const providerChipHandlers = new WeakMap<HTMLButtonElement, () => void>();
const panelCallbacks = new WeakMap<HTMLElement, RenderCallbacks>();
const updateInfoBindings = new WeakMap<HTMLElement, UpdateInfo>();
let settingsOpenChain: Promise<void> = Promise.resolve();

function persistSettingsOpen(open: boolean): void {
    settingsOpenChain = settingsOpenChain
        .then(() => commands.setFlyoutSettingsOpen(open).then(() => undefined))
        .catch(() => undefined);
}

function statusTag(
    provider: ProviderSnapshot_Serialize,
    cardSeverity: QuotaSeverity,
    t: UiDictionary,
): HTMLElement {
    const stale =
        provider.displayMode === "quota" &&
        (provider.dataSource.endsWith("-stale") || provider.dataSource.endsWith("-cached"))
            ? h("span", "stale-badge", t.cachedBadge)
            : null;
    const exhausted =
        cardSeverity === "exhausted" ? h("span", "exhausted-badge", t.exhaustedBadge) : null;

    let statusNode: HTMLElement | null;
    switch (provider.attention) {
        case "needsInput":
            statusNode = h("span", "status status-attention", t.status.needsInput);
            break;
        case "working":
            statusNode = h(
                "span",
                "status status-working",
                h("span", "working-dot"),
                t.status.working,
            );
            break;
        default:
            statusNode =
                cardSeverity === "exhausted"
                    ? null
                    : h("span", "status status-muted", t.status.idle);
            break;
    }
    const actionHint = svgIcon(arrowUpRightIconMarkup(), "provider-action-hint");
    const badges = [exhausted, stale, statusNode, actionHint].filter(
        (n): n is HTMLElement => n !== null,
    );
    return h("span", "provider-badges", ...badges);
}

function bindResetClockHover(resetEl: HTMLElement): void {
    if (resetEl.dataset.hoverBound === "1") return;
    resetEl.dataset.hoverBound = "1";
    resetEl.addEventListener("pointerenter", () => {
        const clock = resetEl.dataset.clockText;
        if (clock) setTextIfChanged(resetEl, clock);
    });
    resetEl.addEventListener("pointerleave", () => {
        const rel = resetEl.dataset.relText;
        if (rel) setTextIfChanged(resetEl, rel);
    });
}

function syncPaceMarker(track: HTMLElement, pace: number | null, t: UiDictionary): void {
    let marker = track.querySelector<HTMLElement>(".pace-marker");
    if (pace === null) {
        marker?.remove();
        return;
    }
    if (!marker) {
        marker = h("span", "pace-marker");
        marker.setAttribute("aria-hidden", "true");
        track.appendChild(marker);
    }
    const leftVal = `${pace}%`;
    if (marker.style.left !== leftVal) {
        marker.style.left = leftVal;
    }
    const tip = t.paceTooltip(pace);
    if (marker.title !== tip) {
        marker.title = tip;
    }
}

function syncQuotaRow(
    existing: HTMLElement | undefined,
    window: QuotaWindow_Serialize,
    locale: UiLocale,
    t: UiDictionary,
): HTMLElement {
    const clamped = clampPercent(window.usedPercent);
    const sev = quotaSeverity(window.usedPercent);
    const pace = computeWindowPacePercent(window);
    const clock = formatResetClockTime(window.resetsAtUnix, locale);
    const barClass = window.kind === "short" ? "bar-short" : "bar-weekly";
    const pctText = formatPercent(window.usedPercent);
    const labelText = t.windowLabel(window.label);
    const resetText = formatWindowReset(window, locale, t);
    const resetDisplay =
        sev === "exhausted" && resetText !== t.resettingLabel && resetText !== t.localFallback
            ? t.resetInPrefix(resetText)
            : resetText;
    const resetTitle = clock ? t.resetAtTooltip(clock) : "";

    const rowClasses = ["quota-row"];
    if (sev === "warning") rowClasses.push("is-warning");
    if (sev === "exhausted") rowClasses.push("is-exhausted");
    const rowClassName = rowClasses.join(" ");
    const barClassName = `flat-bar ${barClass}`;
    const widthPct = `${clamped ?? 0}%`;
    const ariaVal = clamped === null ? "0" : String(Math.round(clamped));
    const ariaLabel = t.progressAria(labelText, pctText);

    if (existing) {
        setClassIfChanged(existing, rowClassName);
        const labelEl = existing.querySelector<HTMLElement>(".quota-label");
        const pctEl = existing.querySelector<HTMLElement>(".quota-percent");
        const trackEl = existing.querySelector<HTMLElement>(".flat-bar");
        const fillEl = existing.querySelector<HTMLElement>(".bar-fill");
        const resetEl = existing.querySelector<HTMLElement>(".quota-reset");
        if (labelEl && pctEl && trackEl && fillEl && resetEl) {
            setTextIfChanged(labelEl, labelText);
            setTextIfChanged(pctEl, pctText);
            setClassIfChanged(trackEl, barClassName);
            setAttrIfChanged(trackEl, "aria-valuenow", ariaVal);
            setAttrIfChanged(trackEl, "aria-label", ariaLabel);
            if (fillEl.style.width !== widthPct) {
                fillEl.style.width = widthPct;
            }
            syncPaceMarker(trackEl, pace, t);
            resetEl.dataset.relText = resetDisplay;
            resetEl.dataset.clockText = clock ?? "";
            if (resetEl.title !== resetTitle) resetEl.title = resetTitle;
            if (!resetEl.matches(":hover")) {
                setTextIfChanged(resetEl, resetDisplay);
            }
            bindResetClockHover(resetEl);
            return existing;
        }
    }

    const fill = h("div", "bar-fill");
    fill.style.width = widthPct;
    const track = h("div", barClassName, fill);
    track.setAttribute("role", "progressbar");
    track.setAttribute("aria-valuemin", "0");
    track.setAttribute("aria-valuemax", "100");
    track.setAttribute("aria-valuenow", ariaVal);
    track.setAttribute("aria-label", ariaLabel);
    syncPaceMarker(track, pace, t);

    const resetEl = h("span", "quota-reset", resetDisplay);
    resetEl.dataset.relText = resetDisplay;
    resetEl.dataset.clockText = clock ?? "";
    if (resetTitle) resetEl.title = resetTitle;
    bindResetClockHover(resetEl);

    const row = h(
        "div",
        rowClassName,
        h("span", "quota-label", labelText),
        h("span", "quota-percent", pctText),
        track,
        resetEl,
    );
    row.dataset.windowKey = `${window.kind}:${window.label}`;
    return row;
}

function focusProvider(
    provider: ProviderSnapshot_Serialize,
    t: UiDictionary,
    onRender: () => void,
): void {
    flyoutState.errorBanner = null;
    void commands.focusProvider(provider.id).catch((err) => {
        const msg = err instanceof Error ? err.message : String(err);
        flyoutState.errorBanner = `${t.focusErrorPrefix}: ${msg}`;
        onRender();
    });
}

export function syncProviderSection(
    existing: HTMLElement | undefined,
    provider: ProviderSnapshot_Serialize,
    locale: UiLocale,
    t: UiDictionary,
    onRender: () => void,
    compact = false,
): HTMLElement {
    const isActivityOnly = provider.displayMode === "activity";
    const cardSeverity = providerQuotaSeverity(provider);
    const detailText = (provider.detailLabel ?? "").trim();
    const isStale =
        provider.displayMode === "quota" &&
        (provider.dataSource.endsWith("-stale") || provider.dataSource.endsWith("-cached"));

    const classes = ["provider"];
    if (provider.attention === "working") classes.push("provider-working");
    if (cardSeverity === "warning") classes.push("provider-warning");
    if (cardSeverity === "exhausted") classes.push("provider-exhausted");
    if (isActivityOnly) {
        classes.push("provider-activity");
        if (compact) classes.push("is-compact");
        if (detailText.length > 0) classes.push("has-detail");
    }
    const sectionClassName = classes.join(" ");
    const ariaLabel = provider.canFocusWindow
        ? t.focusActionHint(provider.name)
        : t.launchActionHint(provider.name);
    const statusSig = `${provider.attention}|${cardSeverity}|${isStale ? "1" : "0"}|${locale}`;

    let section = existing;
    if (!section) {
        const head = h(
            "div",
            "provider-head",
            h(
                "div",
                "provider-title",
                svgIcon(providerIconMarkup(provider.id)),
                h("span", "provider-name", provider.name),
            ),
            statusTag(provider, cardSeverity, t),
        );
        head.dataset.statusSig = statusSig;

        section = h("section", sectionClassName, head);
        section.dataset.sectionKey = `provider:${provider.id}`;
        section.dataset.focusKey = `provider:${provider.id}`;
        section.setAttribute("role", "button");
        section.tabIndex = 0;

        const targetSection = section;
        section.addEventListener("click", () => {
            const bound = providerBindings.get(targetSection);
            if (bound) focusProvider(bound.provider, bound.t, bound.onRender);
        });
        section.addEventListener("keydown", (event) => {
            if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                const bound = providerBindings.get(targetSection);
                if (bound) focusProvider(bound.provider, bound.t, bound.onRender);
            }
        });
    }

    providerBindings.set(section, { provider, t, onRender });
    setClassIfChanged(section, sectionClassName);
    setAttrIfChanged(section, "aria-label", ariaLabel);

    const head = section.firstElementChild as HTMLElement;
    const nameEl = head.querySelector<HTMLElement>(".provider-name");
    if (nameEl) {
        setTextIfChanged(nameEl, provider.name);
    }
    if (head.dataset.statusSig !== statusSig) {
        head.dataset.statusSig = statusSig;
        const oldStatus = head.children[1];
        const nextStatus = statusTag(provider, cardSeverity, t);
        if (oldStatus) {
            oldStatus.replaceWith(nextStatus);
        } else {
            head.append(nextStatus);
        }
    }

    const bodyChildren: HTMLElement[] = [head];
    if (isActivityOnly) {
        if (detailText.length > 0) {
            let detail = section.querySelector<HTMLElement>(":scope > .provider-detail");
            if (!detail) {
                detail = h("div", "provider-detail", detailText);
            } else {
                setTextIfChanged(detail, detailText);
            }
            if (detail.title !== detailText) {
                detail.title = detailText;
            }
            bodyChildren.push(detail);
        }
    } else {
        const existingRows = new Map<string, HTMLElement>();
        for (const child of Array.from(section.children)) {
            if (child instanceof HTMLElement && child.dataset.windowKey) {
                existingRows.set(child.dataset.windowKey, child);
            }
        }
        for (const w of provider.windows) {
            const wKey = `${w.kind}:${w.label}`;
            bodyChildren.push(syncQuotaRow(existingRows.get(wKey), w, locale, t));
        }
    }

    reconcileChildren(section, bodyChildren);
    return section;
}

export function syncEmptyStateSection(
    existing: HTMLElement | undefined,
    t: UiDictionary,
    onApplySnapshot: (snap: AppSnapshot_Serialize) => void,
    onRender: () => void,
    allHidden = false,
): HTMLElement {
    const titleText = allHidden ? t.hiddenEmptyTitle : t.emptyTitle;
    const descText = allHidden ? t.hiddenEmptyDescription : t.emptyDescription;
    const btnText = flyoutState.scanning ? t.emptyScanning : t.emptyScanAgain;

    if (existing) {
        panelCallbacks.set(existing, { t, onApplySnapshot, onRender });
        const titleEl = existing.querySelector<HTMLElement>(".empty-state-title");
        const descEl = existing.querySelector<HTMLElement>(".empty-state-desc");
        const btnEl = existing.querySelector<HTMLButtonElement>(".refresh-button");
        if (titleEl && descEl && btnEl) {
            setTextIfChanged(titleEl, titleText);
            setTextIfChanged(descEl, descText);
            setTextIfChanged(btnEl, btnText);
            btnEl.disabled = flyoutState.scanning;
            btnEl.hidden = allHidden;
            return existing;
        }
    }

    const refreshButton = h("button", "refresh-button", btnText);
    refreshButton.type = "button";
    refreshButton.disabled = flyoutState.scanning;
    refreshButton.hidden = allHidden;
    refreshButton.dataset.focusKey = "refresh";

    const section = h(
        "section",
        "empty-state",
        svgIcon(emptyStateIconMarkup(), "empty-state-icon"),
        h("div", "empty-state-title", titleText),
        h("p", "empty-state-desc", descText),
        refreshButton,
    );
    section.dataset.sectionKey = "emptyState";
    panelCallbacks.set(section, { t, onApplySnapshot, onRender });

    refreshButton.addEventListener("click", () => {
        const cb = panelCallbacks.get(section);
        if (!cb || flyoutState.scanning) return;
        flyoutState.scanning = true;
        flyoutState.errorBanner = null;
        cb.onRender();
        void commands
            .refreshNow()
            .then((snap) => {
                flyoutState.scanning = false;
                cb.onApplySnapshot(snap);
            })
            .catch((err) => {
                flyoutState.scanning = false;
                const msg = err instanceof Error ? err.message : String(err);
                flyoutState.errorBanner = `${cb.t.settingErrorPrefix}: ${msg}`;
                cb.onRender();
            });
    });

    return section;
}

function createCheckbox(
    key: string,
    label: string,
    checked: boolean,
    onChange: (enabled: boolean) => void,
): HTMLElement {
    const input = h("input", "toggle-input");
    input.type = "checkbox";
    input.checked = checked;
    input.disabled = flyoutState.savingSetting;
    input.dataset.focusKey = key;
    checkboxHandlers.set(input, onChange);
    input.addEventListener("change", () => {
        checkboxHandlers.get(input)?.(input.checked);
    });
    const track = h("span", "toggle-track", h("span", "toggle-thumb"));
    track.setAttribute("aria-hidden", "true");
    const control = h("span", "toggle-control", input, track);
    const row = h("label", "setting toggle-row", h("span", "setting-label", label), control);
    row.dataset.settingKey = key;
    return row;
}

function updateCheckbox(
    panel: HTMLElement,
    key: string,
    label: string,
    checked: boolean,
    onChange: (enabled: boolean) => void,
): void {
    const row = panel.querySelector<HTMLElement>(`[data-setting-key="${CSS.escape(key)}"]`);
    if (!row) return;
    const input = row.querySelector<HTMLInputElement>("input");
    const span = row.querySelector<HTMLElement>(".setting-label");
    if (input) {
        checkboxHandlers.set(input, onChange);
        if (input.checked !== checked) input.checked = checked;
        if (input.disabled !== flyoutState.savingSetting) {
            input.disabled = flyoutState.savingSetting;
        }
    }
    if (span) {
        setTextIfChanged(span, label);
    }
}

function syncProviderChips(
    panel: HTMLElement,
    snapshot: AppSnapshot_Serialize,
    t: UiDictionary,
    onApplySnapshot: (snap: AppSnapshot_Serialize) => void,
    onRender: () => void,
): void {
    let section = panel.querySelector<HTMLElement>(".provider-visibility-row");
    const detected = snapshot.detectedProviders;
    if (detected.length === 0) {
        section?.remove();
        return;
    }

    const hiddenSet = new Set(snapshot.settings.hiddenProviders);
    if (!section) {
        section = h(
            "div",
            "provider-visibility-row",
            h("span", "settings-group-label", t.settingsGroupProviders),
            h("div", "provider-chip-group"),
        );
        const anchor = panel.querySelector<HTMLElement>('[data-group-label="taskbar"]');
        if (anchor) {
            panel.insertBefore(section, anchor);
        } else {
            panel.append(section);
        }
    }

    const labelEl = section.querySelector<HTMLElement>(".settings-group-label");
    if (labelEl) setTextIfChanged(labelEl, t.settingsGroupProviders);

    const group = section.querySelector<HTMLElement>(".provider-chip-group");
    if (!group) return;

    const existing = new Map<string, HTMLButtonElement>();
    for (const child of Array.from(group.children)) {
        if (child instanceof HTMLButtonElement && child.dataset.providerId) {
            existing.set(child.dataset.providerId, child);
        }
    }

    const nextChips: HTMLButtonElement[] = detected.map((meta) => {
        const isVisible = !hiddenSet.has(meta.id);
        let chip = existing.get(meta.id);
        if (!chip) {
            chip = h(
                "button",
                isVisible ? "provider-chip is-active" : "provider-chip",
                svgIcon(providerIconMarkup(meta.id), "provider-chip-icon"),
                h("span", undefined, meta.name),
            );
            chip.type = "button";
            chip.dataset.providerId = meta.id;
            chip.dataset.focusKey = `providerToggle:${meta.id}`;
            const targetChip = chip;
            chip.addEventListener("click", () => {
                providerChipHandlers.get(targetChip)?.();
            });
        } else {
            setClassIfChanged(chip, isVisible ? "provider-chip is-active" : "provider-chip");
            const textSpan = chip.querySelector<HTMLElement>(":scope > span:last-child");
            if (textSpan) setTextIfChanged(textSpan, meta.name);
        }
        chip.disabled = flyoutState.savingSetting;
        setAttrIfChanged(chip, "aria-pressed", String(isVisible));
        providerChipHandlers.set(chip, () => {
            if (flyoutState.savingSetting) return;
            toggleSetting(
                () => commands.setProviderVisible(meta.id, !isVisible),
                t,
                onApplySnapshot,
                onRender,
            );
        });
        return chip;
    });

    reconcileChildren(group, nextChips);
}

function toggleSetting(
    action: () => Promise<AppSnapshot_Serialize>,
    t: UiDictionary,
    onApplySnapshot: (snap: AppSnapshot_Serialize) => void,
    onRender: () => void,
): void {
    flyoutState.savingSetting = true;
    flyoutState.errorBanner = null;
    onRender();
    void action()
        .then((snap) => {
            flyoutState.savingSetting = false;
            onApplySnapshot(snap);
        })
        .catch((err) => {
            flyoutState.savingSetting = false;
            const msg = err instanceof Error ? err.message : String(err);
            flyoutState.errorBanner = `${t.settingErrorPrefix}: ${msg}`;
            onRender();
        });
}

function createPlacementSelector(
    snapshot: AppSnapshot_Serialize,
    t: UiDictionary,
    onApplySnapshot: (snap: AppSnapshot_Serialize) => void,
    onRender: () => void,
): HTMLElement {
    const options: TaskbarPlacement[] = ["auto", "left", "beforeTray"];
    const buttons = options.map((opt) => {
        const active = snapshot.settings.taskbarPlacement === opt;
        const btn = h(
            "button",
            active ? "placement-btn is-active" : "placement-btn",
            t.placementOptions[opt],
        );
        btn.type = "button";
        btn.disabled = flyoutState.savingSetting;
        btn.dataset.focusKey = `placement:${opt}`;
        btn.dataset.placementOpt = opt;
        btn.setAttribute("aria-pressed", String(active));
        placementHandlers.set(btn, () => {
            if (flyoutState.current?.settings.taskbarPlacement === opt || flyoutState.savingSetting) {
                return;
            }
            toggleSetting(() => commands.setTaskbarPlacement(opt), t, onApplySnapshot, onRender);
        });
        btn.addEventListener("click", () => {
            placementHandlers.get(btn)?.();
        });
        return btn;
    });
    return h(
        "div",
        "placement-row",
        h("span", "placement-label", t.placementLabel),
        h("div", "placement-group", ...buttons),
    );
}

function updatePlacementSelector(
    panel: HTMLElement,
    snapshot: AppSnapshot_Serialize,
    t: UiDictionary,
    onApplySnapshot: (snap: AppSnapshot_Serialize) => void,
    onRender: () => void,
): void {
    const labelEl = panel.querySelector<HTMLElement>(".placement-label");
    if (labelEl) setTextIfChanged(labelEl, t.placementLabel);

    const options: TaskbarPlacement[] = ["auto", "left", "beforeTray"];
    for (const opt of options) {
        const btn = panel.querySelector<HTMLButtonElement>(
            `button[data-placement-opt="${opt}"]`,
        );
        if (!btn) continue;
        const active = snapshot.settings.taskbarPlacement === opt;
        setClassIfChanged(btn, active ? "placement-btn is-active" : "placement-btn");
        setTextIfChanged(btn, t.placementOptions[opt]);
        btn.disabled = flyoutState.savingSetting;
        setAttrIfChanged(btn, "aria-pressed", String(active));
        placementHandlers.set(btn, () => {
            if (flyoutState.current?.settings.taskbarPlacement === opt || flyoutState.savingSetting) {
                return;
            }
            toggleSetting(() => commands.setTaskbarPlacement(opt), t, onApplySnapshot, onRender);
        });
    }
}

export function syncUpdateBannerSection(
    existing: HTMLElement | undefined,
    info: UpdateInfo,
    t: UiDictionary,
    onRender: () => void,
): HTMLElement {
    const btnText = flyoutState.installingUpdate ? t.updateInstalling : t.updateInstallBtn;
    const titleText = t.updateAvailableTitle(info.version);

    if (existing) {
        updateInfoBindings.set(existing, info);
        panelCallbacks.set(existing, { t, onApplySnapshot: () => undefined, onRender });
        const textEl = existing.querySelector<HTMLElement>(".update-banner-text");
        const btnEl = existing.querySelector<HTMLButtonElement>(".update-install-btn");
        if (textEl && btnEl) {
            setTextIfChanged(textEl, titleText);
            setTextIfChanged(btnEl, btnText);
            btnEl.disabled = flyoutState.installingUpdate;
            return existing;
        }
    }

    const installBtn = h("button", "update-install-btn", btnText);
    installBtn.type = "button";
    installBtn.disabled = flyoutState.installingUpdate;
    installBtn.dataset.focusKey = "installUpdate";

    const banner = h(
        "div",
        "update-banner",
        h("span", "update-banner-text", titleText),
        installBtn,
    );
    banner.dataset.sectionKey = "updateBanner";
    updateInfoBindings.set(banner, info);
    panelCallbacks.set(banner, { t, onApplySnapshot: () => undefined, onRender });

    installBtn.addEventListener("click", () => {
        const cb = panelCallbacks.get(banner);
        if (!cb || flyoutState.installingUpdate) return;
        flyoutState.installingUpdate = true;
        flyoutState.errorBanner = null;
        cb.onRender();
        void commands.installUpdate().catch((err) => {
            flyoutState.installingUpdate = false;
            const msg = err instanceof Error ? err.message : String(err);
            flyoutState.errorBanner = `${cb.t.updateErrorPrefix}: ${msg}`;
            cb.onRender();
        });
    });

    return banner;
}

function createVersionRow(
    panel: HTMLElement,
    snapshot: AppSnapshot_Serialize,
    t: UiDictionary,
): HTMLElement {
    const checkBtn = h(
        "button",
        "check-updates-btn",
        flyoutState.checkingUpdates ? t.updateChecking : t.updateCheckBtn,
    );
    checkBtn.type = "button";
    checkBtn.disabled = flyoutState.checkingUpdates || flyoutState.installingUpdate;
    checkBtn.dataset.focusKey = "checkUpdates";
    checkBtn.addEventListener("click", () => {
        const cb = panelCallbacks.get(panel);
        if (!cb || flyoutState.checkingUpdates) return;
        flyoutState.checkingUpdates = true;
        flyoutState.updateCheckNote = null;
        flyoutState.errorBanner = null;
        cb.onRender();
        void commands
            .checkForUpdates()
            .then((found) => {
                flyoutState.checkingUpdates = false;
                if (!found) {
                    flyoutState.updateCheckNote = cb.t.updateUpToDate;
                }
                cb.onRender();
            })
            .catch((err) => {
                flyoutState.checkingUpdates = false;
                const msg = err instanceof Error ? err.message : String(err);
                flyoutState.errorBanner = `${cb.t.updateErrorPrefix}: ${msg}`;
                cb.onRender();
            });
    });

    const meta = h("div", "version-meta", h("span", "version-tag", `v${snapshot.appVersion}`));
    if (flyoutState.updateCheckNote && !snapshot.updateAvailable) {
        meta.append(h("span", "version-note", flyoutState.updateCheckNote));
    }
    return h("div", "version-row", meta, checkBtn);
}

function updateVersionRow(
    panel: HTMLElement,
    snapshot: AppSnapshot_Serialize,
    t: UiDictionary,
): void {
    const tagEl = panel.querySelector<HTMLElement>(".version-tag");
    if (tagEl) setTextIfChanged(tagEl, `v${snapshot.appVersion}`);

    const metaEl = panel.querySelector<HTMLElement>(".version-meta");
    if (metaEl) {
        const noteText =
            flyoutState.updateCheckNote && !snapshot.updateAvailable
                ? flyoutState.updateCheckNote
                : null;
        const noteEl = metaEl.querySelector<HTMLElement>(".version-note");
        if (noteText) {
            if (noteEl) {
                setTextIfChanged(noteEl, noteText);
            } else {
                metaEl.append(h("span", "version-note", noteText));
            }
        } else if (noteEl) {
            noteEl.remove();
        }
    }

    const checkBtn = panel.querySelector<HTMLButtonElement>(".check-updates-btn");
    if (checkBtn) {
        setTextIfChanged(checkBtn, flyoutState.checkingUpdates ? t.updateChecking : t.updateCheckBtn);
        checkBtn.disabled = flyoutState.checkingUpdates || flyoutState.installingUpdate;
    }
}

export function syncSettingsPanel(
    existing: HTMLElement | undefined,
    snapshot: AppSnapshot_Serialize,
    t: UiDictionary,
    isOpen: boolean,
    onApplySnapshot: (snap: AppSnapshot_Serialize) => void,
    onRender: () => void,
): HTMLElement {
    const accClass = isOpen ? "settings-accordion is-open" : "settings-accordion";

    if (existing) {
        setClassIfChanged(existing, accClass);
        setAttrIfChanged(existing, "aria-hidden", String(!isOpen));
        existing.toggleAttribute("inert", !isOpen);
        panelCallbacks.set(existing, { t, onApplySnapshot, onRender });
        updateCheckbox(existing, "setting:autostart", t.autostartLabel, snapshot.settings.autostartEnabled, (enabled) =>
            toggleSetting(() => commands.setAutostart(enabled), t, onApplySnapshot, onRender),
        );
        updateCheckbox(
            existing,
            "setting:claudeHooks",
            t.claudeHooksLabel,
            snapshot.settings.claudeHooksEnabled,
            (enabled) =>
                toggleSetting(() => commands.setClaudeHooks(enabled), t, onApplySnapshot, onRender),
        );
        updateCheckbox(
            existing,
            "setting:autoUpdate",
            t.autoUpdateLabel,
            snapshot.settings.autoUpdateEnabled,
            (enabled) =>
                toggleSetting(() => commands.setAutoUpdate(enabled), t, onApplySnapshot, onRender),
        );
        updatePlacementSelector(existing, snapshot, t, onApplySnapshot, onRender);
        updateVersionRow(existing, snapshot, t);
        const behaviorLabel = existing.querySelector<HTMLElement>('[data-group-label="behavior"]');
        if (behaviorLabel) setTextIfChanged(behaviorLabel, t.settingsGroupBehavior);
        const taskbarLabel = existing.querySelector<HTMLElement>('[data-group-label="taskbar"]');
        if (taskbarLabel) setTextIfChanged(taskbarLabel, t.settingsGroupTaskbar);
        const innerPanel = existing.querySelector<HTMLElement>(".settings");
        if (innerPanel) {
            syncProviderChips(innerPanel, snapshot, t, onApplySnapshot, onRender);
        }
        return existing;
    }

    const accordion = h("div", accClass);
    accordion.dataset.sectionKey = "settings";
    accordion.setAttribute("aria-hidden", String(!isOpen));
    accordion.toggleAttribute("inert", !isOpen);
    panelCallbacks.set(accordion, { t, onApplySnapshot, onRender });

    const behaviorGroup = h("span", "settings-group-label", t.settingsGroupBehavior);
    behaviorGroup.dataset.groupLabel = "behavior";
    const taskbarGroup = h("span", "settings-group-label", t.settingsGroupTaskbar);
    taskbarGroup.dataset.groupLabel = "taskbar";

    const inner = h("div", "settings-inner");
    const panel = h("div", "settings");
    panel.append(
        behaviorGroup,
        createCheckbox("setting:autostart", t.autostartLabel, snapshot.settings.autostartEnabled, (enabled) =>
            toggleSetting(() => commands.setAutostart(enabled), t, onApplySnapshot, onRender),
        ),
        createCheckbox(
            "setting:claudeHooks",
            t.claudeHooksLabel,
            snapshot.settings.claudeHooksEnabled,
            (enabled) =>
                toggleSetting(() => commands.setClaudeHooks(enabled), t, onApplySnapshot, onRender),
        ),
        createCheckbox(
            "setting:autoUpdate",
            t.autoUpdateLabel,
            snapshot.settings.autoUpdateEnabled,
            (enabled) =>
                toggleSetting(() => commands.setAutoUpdate(enabled), t, onApplySnapshot, onRender),
        ),
        taskbarGroup,
        createPlacementSelector(snapshot, t, onApplySnapshot, onRender),
        createVersionRow(accordion, snapshot, t),
    );
    syncProviderChips(panel, snapshot, t, onApplySnapshot, onRender);
    inner.append(panel);
    accordion.append(inner);
    return accordion;
}

export function syncHeaderSection(
    existing: HTMLElement | undefined,
    snapshot: AppSnapshot_Serialize,
    t: UiDictionary,
    onRender: () => void,
): HTMLElement {
    const detectedText = t.detected(snapshot.detectedCount);
    const expanded = String(flyoutState.settingsOpen);

    if (existing) {
        panelCallbacks.set(existing, { t, onApplySnapshot: () => undefined, onRender });
        const detectedEl = existing.querySelector<HTMLElement>(".detected");
        const gearEl = existing.querySelector<HTMLButtonElement>(".gear-button");
        if (detectedEl && gearEl) {
            setTextIfChanged(detectedEl, detectedText);
            if (gearEl.title !== t.settingsAria) gearEl.title = t.settingsAria;
            setAttrIfChanged(gearEl, "aria-label", t.settingsAria);
            setAttrIfChanged(gearEl, "aria-expanded", expanded);
            return existing;
        }
    }

    const gear = h("button", "gear-button");
    gear.type = "button";
    gear.dataset.focusKey = "gear";
    gear.title = t.settingsAria;
    gear.setAttribute("aria-label", t.settingsAria);
    gear.setAttribute("aria-expanded", expanded);
    gear.append(svgIcon(gearIconMarkup()));

    const header = h(
        "header",
        "flyout-header",
        h("span", "flyout-title", "QuotaPulse"),
        h("div", "flyout-meta", h("span", "detected", detectedText), gear),
    );
    header.dataset.sectionKey = "header";
    panelCallbacks.set(header, { t, onApplySnapshot: () => undefined, onRender });

    gear.addEventListener("click", () => {
        const cb = panelCallbacks.get(header);
        flyoutState.settingsOpen = !flyoutState.settingsOpen;
        persistSettingsOpen(flyoutState.settingsOpen);
        cb?.onRender();
    });

    return header;
}

export function syncFooterSection(
    existing: HTMLElement | undefined,
    snapshot: AppSnapshot_Serialize,
    t: UiDictionary,
    onApplySnapshot: (snap: AppSnapshot_Serialize) => void,
    onRender: () => void,
): HTMLElement {
    const ageText = formatAge(snapshot.updatedUnixMs, t);
    const btnClass = flyoutState.scanning ? "footer-refresh-btn is-spinning" : "footer-refresh-btn";

    if (existing) {
        panelCallbacks.set(existing, { t, onApplySnapshot, onRender });
        const ageEl = existing.querySelector<HTMLElement>("#updated-label");
        const btnEl = existing.querySelector<HTMLButtonElement>(".footer-refresh-btn");
        if (ageEl && btnEl) {
            setTextIfChanged(ageEl, ageText);
            setClassIfChanged(btnEl, btnClass);
            btnEl.disabled = flyoutState.scanning;
            if (btnEl.title !== t.refreshNowAria) btnEl.title = t.refreshNowAria;
            setAttrIfChanged(btnEl, "aria-label", t.refreshNowAria);
            return existing;
        }
    }

    const ageSpan = h("span", "footer-age", ageText);
    ageSpan.id = "updated-label";

    const refreshBtn = h("button", btnClass);
    refreshBtn.type = "button";
    refreshBtn.disabled = flyoutState.scanning;
    refreshBtn.dataset.focusKey = "footerRefresh";
    refreshBtn.title = t.refreshNowAria;
    refreshBtn.setAttribute("aria-label", t.refreshNowAria);
    refreshBtn.append(svgIcon(refreshIconMarkup()));

    const footer = h("footer", "flyout-footer", ageSpan, refreshBtn);
    footer.dataset.sectionKey = "footer";
    panelCallbacks.set(footer, { t, onApplySnapshot, onRender });

    refreshBtn.addEventListener("click", () => {
        const cb = panelCallbacks.get(footer);
        if (!cb || flyoutState.scanning) return;
        flyoutState.scanning = true;
        flyoutState.errorBanner = null;
        cb.onRender();
        void commands
            .refreshNow()
            .then((snap) => {
                flyoutState.scanning = false;
                cb.onApplySnapshot(snap);
            })
            .catch((err) => {
                flyoutState.scanning = false;
                const msg = err instanceof Error ? err.message : String(err);
                flyoutState.errorBanner = `${cb.t.settingErrorPrefix}: ${msg}`;
                cb.onRender();
            });
    });

    return footer;
}
