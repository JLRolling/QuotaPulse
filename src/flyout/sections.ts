import { commands } from "../bindings";
import type {
    AppSnapshot_Serialize,
    ProviderSnapshot_Serialize,
    QuotaWindow_Serialize,
    TaskbarPlacement,
    UpdateInfo,
} from "../bindings";
import { clampPercent, formatPercent, h, svgIcon } from "../dom";
import { formatWindowReset, type UiDictionary, type UiLocale } from "../i18n.ts";
import {
    emptyStateIconMarkup,
    gearIconMarkup,
    providerIconMarkup,
    refreshIconMarkup,
} from "../icons.ts";
import { providerQuotaSeverity, quotaSeverity, type QuotaSeverity } from "../quotaStatus.ts";
import { flyoutState } from "./state.ts";

export function formatAge(updatedUnixMs: number | null, t: UiDictionary): string {
    if (updatedUnixMs === null) return t.waitingForData;
    const seconds = Math.max(0, Math.floor((Date.now() - updatedUnixMs) / 1000));
    if (seconds < 5) return t.justNow;
    if (seconds < 60) return t.updatedSeconds(seconds);
    return t.updatedMinutes(Math.floor(seconds / 60));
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

    let statusNode: HTMLElement;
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
            statusNode = h("span", "status status-muted", t.status.idle);
            break;
    }
    const badges = [exhausted, stale, statusNode].filter((n): n is HTMLElement => n !== null);
    return badges.length > 1 ? h("span", "provider-badges", ...badges) : statusNode;
}

function quotaRow(
    window: QuotaWindow_Serialize,
    locale: UiLocale,
    t: UiDictionary,
): HTMLElement {
    const clamped = clampPercent(window.usedPercent);
    const sev = quotaSeverity(window.usedPercent);
    const fill = h("div", "bar-fill");
    fill.style.width = `${clamped ?? 0}%`;
    const barClass = window.kind === "short" ? "bar-short" : "bar-weekly";
    const pctText = formatPercent(window.usedPercent);
    const labelText = t.windowLabel(window.label);
    const resetText = formatWindowReset(window, locale, t);
    const resetDisplay =
        sev === "exhausted" && resetText !== t.resettingLabel && resetText !== t.localFallback
            ? t.resetInPrefix(resetText)
            : resetText;
    const track = h("div", `flat-bar ${barClass}`, fill);
    track.setAttribute("role", "progressbar");
    track.setAttribute("aria-valuemin", "0");
    track.setAttribute("aria-valuemax", "100");
    track.setAttribute("aria-valuenow", clamped === null ? "0" : String(Math.round(clamped)));
    track.setAttribute("aria-label", t.progressAria(labelText, pctText));

    const rowClasses = ["quota-row"];
    if (sev === "warning") rowClasses.push("is-warning");
    if (sev === "exhausted") rowClasses.push("is-exhausted");

    return h(
        "div",
        rowClasses.join(" "),
        h("span", "quota-label", labelText),
        h("span", "quota-percent", pctText),
        track,
        h("span", "quota-reset", resetDisplay),
    );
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

export function providerSection(
    provider: ProviderSnapshot_Serialize,
    locale: UiLocale,
    t: UiDictionary,
    onRender: () => void,
): HTMLElement {
    const isActivityOnly = provider.displayMode === "activity";
    const cardSeverity = providerQuotaSeverity(provider);
    const detailText = (provider.detailLabel ?? "").trim();
    const classes = ["provider"];
    if (provider.attention === "working") classes.push("provider-working");
    if (cardSeverity === "warning") classes.push("provider-warning");
    if (cardSeverity === "exhausted") classes.push("provider-exhausted");
    if (isActivityOnly) {
        classes.push("provider-activity");
        if (detailText.length > 0) classes.push("has-detail");
    }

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

    const bodyNodes: HTMLElement[] = [head];
    if (isActivityOnly) {
        if (detailText.length > 0) {
            const detail = h("div", "provider-detail", detailText);
            detail.title = detailText;
            bodyNodes.push(detail);
        }
    } else {
        bodyNodes.push(...provider.windows.map((w) => quotaRow(w, locale, t)));
    }

    const section = h("section", classes.join(" "), ...bodyNodes);
    section.dataset.focusKey = `provider:${provider.id}`;
    section.setAttribute("role", "button");
    section.setAttribute(
        "aria-label",
        provider.canFocusWindow
            ? t.focusActionHint(provider.name)
            : t.launchActionHint(provider.name),
    );
    section.tabIndex = 0;
    section.addEventListener("click", () => focusProvider(provider, t, onRender));
    section.addEventListener("keydown", (event) => {
        if (event.key === "Enter" || event.key === " ") {
            event.preventDefault();
            focusProvider(provider, t, onRender);
        }
    });
    return section;
}

export function emptyStateSection(
    t: UiDictionary,
    onApplySnapshot: (snap: AppSnapshot_Serialize) => void,
    onRender: () => void,
): HTMLElement {
    const refreshButton = h(
        "button",
        "refresh-button",
        flyoutState.scanning ? t.emptyScanning : t.emptyScanAgain,
    );
    refreshButton.type = "button";
    refreshButton.disabled = flyoutState.scanning;
    refreshButton.dataset.focusKey = "refresh";
    refreshButton.addEventListener("click", () => {
        if (flyoutState.scanning) return;
        flyoutState.scanning = true;
        flyoutState.errorBanner = null;
        onRender();
        void commands
            .refreshNow()
            .then((snap) => {
                flyoutState.scanning = false;
                onApplySnapshot(snap);
            })
            .catch(() => {
                flyoutState.scanning = false;
                onRender();
            });
    });

    return h(
        "section",
        "empty-state",
        svgIcon(emptyStateIconMarkup(), "empty-state-icon"),
        h("div", "empty-state-title", t.emptyTitle),
        h("p", "empty-state-desc", t.emptyDescription),
        refreshButton,
    );
}

function checkbox(
    key: string,
    label: string,
    checked: boolean,
    onChange: (enabled: boolean) => void,
): HTMLElement {
    const input = h("input");
    input.type = "checkbox";
    input.checked = checked;
    input.disabled = flyoutState.savingSetting;
    input.dataset.focusKey = key;
    input.addEventListener("change", () => onChange(input.checked));
    return h("label", "setting", input, h("span", undefined, label));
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

function placementSelector(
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
        btn.setAttribute("aria-pressed", String(active));
        btn.addEventListener("click", () => {
            if (active || flyoutState.savingSetting) return;
            toggleSetting(() => commands.setTaskbarPlacement(opt), t, onApplySnapshot, onRender);
        });
        return btn;
    });
    return h(
        "div",
        "placement-row",
        h("span", undefined, t.placementLabel),
        h("div", "placement-group", ...buttons),
    );
}

export function updateBannerSection(
    info: UpdateInfo,
    t: UiDictionary,
    onRender: () => void,
): HTMLElement {
    const installBtn = h(
        "button",
        "update-install-btn",
        flyoutState.installingUpdate ? t.updateInstalling : t.updateInstallBtn,
    );
    installBtn.type = "button";
    installBtn.disabled = flyoutState.installingUpdate;
    installBtn.dataset.focusKey = "installUpdate";
    installBtn.addEventListener("click", () => {
        if (flyoutState.installingUpdate) return;
        flyoutState.installingUpdate = true;
        flyoutState.errorBanner = null;
        onRender();
        void commands.installUpdate().catch((err) => {
            flyoutState.installingUpdate = false;
            const msg = err instanceof Error ? err.message : String(err);
            flyoutState.errorBanner = `${t.updateErrorPrefix}: ${msg}`;
            onRender();
        });
    });

    return h(
        "div",
        "update-banner",
        h("span", "update-banner-text", t.updateAvailableTitle(info.version)),
        installBtn,
    );
}

function versionRow(
    snapshot: AppSnapshot_Serialize,
    t: UiDictionary,
    onRender: () => void,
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
        if (flyoutState.checkingUpdates) return;
        flyoutState.checkingUpdates = true;
        flyoutState.updateCheckNote = null;
        flyoutState.errorBanner = null;
        onRender();
        void commands
            .checkForUpdates()
            .then((found) => {
                flyoutState.checkingUpdates = false;
                if (!found) {
                    flyoutState.updateCheckNote = t.updateUpToDate;
                }
                onRender();
            })
            .catch((err) => {
                flyoutState.checkingUpdates = false;
                const msg = err instanceof Error ? err.message : String(err);
                flyoutState.errorBanner = `${t.updateErrorPrefix}: ${msg}`;
                onRender();
            });
    });

    const meta = h("div", "version-meta", h("span", "version-tag", `v${snapshot.appVersion}`));
    if (flyoutState.updateCheckNote && !snapshot.updateAvailable) {
        meta.append(h("span", "version-note", flyoutState.updateCheckNote));
    }
    return h("div", "version-row", meta, checkBtn);
}

export function settingsPanel(
    snapshot: AppSnapshot_Serialize,
    t: UiDictionary,
    onApplySnapshot: (snap: AppSnapshot_Serialize) => void,
    onRender: () => void,
): HTMLElement {
    return h(
        "div",
        "settings",
        checkbox("setting:autostart", t.autostartLabel, snapshot.settings.autostartEnabled, (enabled) =>
            toggleSetting(() => commands.setAutostart(enabled), t, onApplySnapshot, onRender),
        ),
        checkbox(
            "setting:claudeHooks",
            t.claudeHooksLabel,
            snapshot.settings.claudeHooksEnabled,
            (enabled) =>
                toggleSetting(() => commands.setClaudeHooks(enabled), t, onApplySnapshot, onRender),
        ),
        checkbox(
            "setting:autoUpdate",
            t.autoUpdateLabel,
            snapshot.settings.autoUpdateEnabled,
            (enabled) =>
                toggleSetting(() => commands.setAutoUpdate(enabled), t, onApplySnapshot, onRender),
        ),
        placementSelector(snapshot, t, onApplySnapshot, onRender),
        versionRow(snapshot, t, onRender),
    );
}

export function headerSection(
    snapshot: AppSnapshot_Serialize,
    t: UiDictionary,
    onRender: () => void,
): HTMLElement {
    const gear = h("button", "gear-button");
    gear.type = "button";
    gear.dataset.focusKey = "gear";
    gear.title = t.settingsAria;
    gear.setAttribute("aria-label", t.settingsAria);
    gear.setAttribute("aria-expanded", String(flyoutState.settingsOpen));
    gear.append(svgIcon(gearIconMarkup()));
    gear.addEventListener("click", () => {
        flyoutState.settingsOpen = !flyoutState.settingsOpen;
        void commands.setFlyoutSettingsOpen(flyoutState.settingsOpen).catch(() => undefined);
        onRender();
    });
    return h(
        "header",
        "flyout-header",
        h("span", "flyout-title", "QuotaPulse"),
        h("div", "flyout-meta", h("span", "detected", t.detected(snapshot.detectedCount)), gear),
    );
}

export function footerSection(
    snapshot: AppSnapshot_Serialize,
    t: UiDictionary,
    onApplySnapshot: (snap: AppSnapshot_Serialize) => void,
    onRender: () => void,
): HTMLElement {
    const ageSpan = h("span", "footer-age", formatAge(snapshot.updatedUnixMs, t));
    ageSpan.id = "updated-label";

    const refreshBtn = h(
        "button",
        flyoutState.scanning ? "footer-refresh-btn is-spinning" : "footer-refresh-btn",
    );
    refreshBtn.type = "button";
    refreshBtn.disabled = flyoutState.scanning;
    refreshBtn.dataset.focusKey = "footerRefresh";
    refreshBtn.title = t.refreshNowAria;
    refreshBtn.setAttribute("aria-label", t.refreshNowAria);
    refreshBtn.append(svgIcon(refreshIconMarkup()));
    refreshBtn.addEventListener("click", () => {
        if (flyoutState.scanning) return;
        flyoutState.scanning = true;
        flyoutState.errorBanner = null;
        onRender();
        void commands
            .refreshNow()
            .then((snap) => {
                flyoutState.scanning = false;
                onApplySnapshot(snap);
            })
            .catch(() => {
                flyoutState.scanning = false;
                onRender();
            });
    });

    return h("footer", "flyout-footer", ageSpan, refreshBtn);
}
