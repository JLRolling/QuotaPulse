import { commands, events } from "./bindings";
import type {
    AppSnapshot_Serialize,
    ProviderId,
    ProviderSnapshot_Serialize,
    QuotaWindow_Serialize,
    TaskbarPlacement,
    UpdateInfo,
} from "./bindings";
import { clampPercent, formatPercent, h, svgIcon } from "./dom";
import { getDictionary, type UiDictionary } from "./i18n";
import {
    emptyStateIconMarkup,
    gearIconMarkup,
    providerIconMarkup,
    refreshIconMarkup,
} from "./icons";
import { applyThemeTokens } from "./theme";

const root = document.getElementById("flyout-root") as HTMLElement;
let current: AppSnapshot_Serialize | null = null;
let settingsOpen = false;
let scanning = false;
let savingSetting = false;
let errorBanner: string | null = null;
let checkingUpdates = false;
let installingUpdate = false;
let updateCheckNote: string | null = null;
let lastBlurredAt = 0;
let previousAttention = new Map<ProviderId, string>();
let liveAnnouncement = "";

function formatAge(updatedUnixMs: number | null, t: UiDictionary): string {
    if (updatedUnixMs === null) return t.waitingForData;
    const seconds = Math.max(0, Math.floor((Date.now() - updatedUnixMs) / 1000));
    if (seconds < 5) return t.justNow;
    if (seconds < 60) return t.updatedSeconds(seconds);
    return t.updatedMinutes(Math.floor(seconds / 60));
}

function statusTag(provider: ProviderSnapshot_Serialize, t: UiDictionary): HTMLElement {
    const stale =
        provider.dataSource.endsWith("-stale") || provider.dataSource.endsWith("-cached")
            ? h("span", "stale-badge", t.cachedBadge)
            : null;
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
    return stale ? h("span", "provider-badges", stale, statusNode) : statusNode;
}

function quotaRow(window: QuotaWindow_Serialize, t: UiDictionary): HTMLElement {
    const clamped = clampPercent(window.usedPercent);
    const fill = h("div", "bar-fill");
    fill.style.width = `${clamped ?? 0}%`;
    const barClass = window.kind === "short" ? "bar-short" : "bar-weekly";
    const pctText = formatPercent(window.usedPercent);
    const labelText = t.windowLabel(window.label);
    const track = h("div", `flat-bar ${barClass}`, fill);
    track.setAttribute("role", "progressbar");
    track.setAttribute("aria-valuemin", "0");
    track.setAttribute("aria-valuemax", "100");
    track.setAttribute("aria-valuenow", clamped === null ? "0" : String(Math.round(clamped)));
    track.setAttribute("aria-label", t.progressAria(labelText, pctText));

    return h(
        "div",
        "quota-row",
        h("span", "quota-label", labelText),
        h("span", "quota-percent", pctText),
        track,
        h("span", "quota-reset", t.resetLabel(window.resetsLabel || t.localFallback)),
    );
}

function focusProvider(provider: ProviderSnapshot_Serialize, t: UiDictionary): void {
    errorBanner = null;
    void commands.focusProvider(provider.id).catch((err) => {
        const msg = err instanceof Error ? err.message : String(err);
        errorBanner = `${t.focusErrorPrefix}: ${msg}`;
        render();
    });
}

function providerSection(provider: ProviderSnapshot_Serialize, t: UiDictionary): HTMLElement {
    const classes = ["provider"];
    if (provider.attention === "working") classes.push("provider-working");
    const section = h(
        "section",
        classes.join(" "),
        h(
            "div",
            "provider-head",
            h(
                "div",
                "provider-title",
                svgIcon(providerIconMarkup(provider.id)),
                h("span", "provider-name", provider.name),
            ),
            statusTag(provider, t),
        ),
        ...provider.windows.map((w) => quotaRow(w, t)),
    );
    section.dataset.focusKey = `provider:${provider.id}`;
    section.setAttribute("role", "button");
    section.setAttribute(
        "aria-label",
        provider.canFocusWindow
            ? t.focusActionHint(provider.name)
            : t.launchActionHint(provider.name),
    );
    section.tabIndex = 0;
    section.addEventListener("click", () => focusProvider(provider, t));
    section.addEventListener("keydown", (event) => {
        if (event.key === "Enter" || event.key === " ") {
            event.preventDefault();
            focusProvider(provider, t);
        }
    });
    return section;
}

function emptyStateSection(t: UiDictionary): HTMLElement {
    const refreshButton = h(
        "button",
        "refresh-button",
        scanning ? t.emptyScanning : t.emptyScanAgain,
    );
    refreshButton.type = "button";
    refreshButton.disabled = scanning;
    refreshButton.dataset.focusKey = "refresh";
    refreshButton.addEventListener("click", () => {
        if (scanning) return;
        scanning = true;
        errorBanner = null;
        render();
        void commands
            .refreshNow()
            .then((snap) => {
                scanning = false;
                applySnapshot(snap);
            })
            .catch(() => {
                scanning = false;
                render();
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
    input.disabled = savingSetting;
    input.dataset.focusKey = key;
    input.addEventListener("change", () => onChange(input.checked));
    return h("label", "setting", input, h("span", undefined, label));
}

function applySnapshot(snapshot: AppSnapshot_Serialize): void {
    applyThemeTokens(snapshot.theme);
    const { t } = getDictionary(snapshot.locale);
    const announcements: string[] = [];
    const nextMap = new Map<ProviderId, string>();
    for (const p of snapshot.providers) {
        nextMap.set(p.id, p.attention);
        if (p.attention === "needsInput" && previousAttention.get(p.id) !== "needsInput") {
            announcements.push(`${p.name}: ${t.status.needsInput}`);
        }
    }
    previousAttention = nextMap;
    if (announcements.length > 0) {
        liveAnnouncement = announcements.join(". ");
    }
    current = snapshot;
    render();
}

function toggleSetting(
    action: () => Promise<AppSnapshot_Serialize>,
    t: UiDictionary,
): void {
    savingSetting = true;
    errorBanner = null;
    render();
    void action()
        .then((snap) => {
            savingSetting = false;
            applySnapshot(snap);
        })
        .catch((err) => {
            savingSetting = false;
            const msg = err instanceof Error ? err.message : String(err);
            errorBanner = `${t.settingErrorPrefix}: ${msg}`;
            render();
        });
}

function placementSelector(snapshot: AppSnapshot_Serialize, t: UiDictionary): HTMLElement {
    const options: TaskbarPlacement[] = ["auto", "left", "beforeTray"];
    const buttons = options.map((opt) => {
        const active = snapshot.settings.taskbarPlacement === opt;
        const btn = h(
            "button",
            active ? "placement-btn is-active" : "placement-btn",
            t.placementOptions[opt],
        );
        btn.type = "button";
        btn.disabled = savingSetting;
        btn.dataset.focusKey = `placement:${opt}`;
        btn.setAttribute("aria-pressed", String(active));
        btn.addEventListener("click", () => {
            if (active || savingSetting) return;
            toggleSetting(() => commands.setTaskbarPlacement(opt), t);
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

function updateBannerSection(info: UpdateInfo, t: UiDictionary): HTMLElement {
    const installBtn = h(
        "button",
        "update-install-btn",
        installingUpdate ? t.updateInstalling : t.updateInstallBtn,
    );
    installBtn.type = "button";
    installBtn.disabled = installingUpdate;
    installBtn.dataset.focusKey = "installUpdate";
    installBtn.addEventListener("click", () => {
        if (installingUpdate) return;
        installingUpdate = true;
        errorBanner = null;
        render();
        void commands.installUpdate().catch((err) => {
            installingUpdate = false;
            const msg = err instanceof Error ? err.message : String(err);
            errorBanner = `${t.updateErrorPrefix}: ${msg}`;
            render();
        });
    });

    return h(
        "div",
        "update-banner",
        h("span", "update-banner-text", t.updateAvailableTitle(info.version)),
        installBtn,
    );
}

function versionRow(snapshot: AppSnapshot_Serialize, t: UiDictionary): HTMLElement {
    const checkBtn = h(
        "button",
        "check-updates-btn",
        checkingUpdates ? t.updateChecking : t.updateCheckBtn,
    );
    checkBtn.type = "button";
    checkBtn.disabled = checkingUpdates || installingUpdate;
    checkBtn.dataset.focusKey = "checkUpdates";
    checkBtn.addEventListener("click", () => {
        if (checkingUpdates) return;
        checkingUpdates = true;
        updateCheckNote = null;
        errorBanner = null;
        render();
        void commands
            .checkForUpdates()
            .then((found) => {
                checkingUpdates = false;
                if (!found) {
                    updateCheckNote = t.updateUpToDate;
                }
                render();
            })
            .catch((err) => {
                checkingUpdates = false;
                const msg = err instanceof Error ? err.message : String(err);
                errorBanner = `${t.updateErrorPrefix}: ${msg}`;
                render();
            });
    });

    const meta = h("div", "version-meta", h("span", "version-tag", `v${snapshot.appVersion}`));
    if (updateCheckNote && !snapshot.updateAvailable) {
        meta.append(h("span", "version-note", updateCheckNote));
    }
    return h("div", "version-row", meta, checkBtn);
}

function settingsPanel(snapshot: AppSnapshot_Serialize, t: UiDictionary): HTMLElement {
    return h(
        "div",
        "settings",
        checkbox("setting:autostart", t.autostartLabel, snapshot.settings.autostartEnabled, (enabled) =>
            toggleSetting(() => commands.setAutostart(enabled), t),
        ),
        checkbox(
            "setting:claudeHooks",
            t.claudeHooksLabel,
            snapshot.settings.claudeHooksEnabled,
            (enabled) => toggleSetting(() => commands.setClaudeHooks(enabled), t),
        ),
        checkbox(
            "setting:autoUpdate",
            t.autoUpdateLabel,
            snapshot.settings.autoUpdateEnabled,
            (enabled) => toggleSetting(() => commands.setAutoUpdate(enabled), t),
        ),
        placementSelector(snapshot, t),
        versionRow(snapshot, t),
    );
}

function header(snapshot: AppSnapshot_Serialize, t: UiDictionary): HTMLElement {
    const gear = h("button", "gear-button");
    gear.type = "button";
    gear.dataset.focusKey = "gear";
    gear.title = t.settingsAria;
    gear.setAttribute("aria-label", t.settingsAria);
    gear.setAttribute("aria-expanded", String(settingsOpen));
    gear.append(svgIcon(gearIconMarkup()));
    gear.addEventListener("click", () => {
        settingsOpen = !settingsOpen;
        void commands.setFlyoutSettingsOpen(settingsOpen).catch(() => undefined);
        render();
    });
    return h(
        "header",
        "flyout-header",
        h("span", "flyout-title", "QuotaPulse"),
        h("div", "flyout-meta", h("span", "detected", t.detected(snapshot.detectedCount)), gear),
    );
}

function triggerRevealAnimation(): void {
    root.style.animation = "none";
    void root.offsetWidth;
    root.style.animation = "";
}

function render(): void {
    if (current === null) return;
    const activeFocusKey =
        document.activeElement instanceof HTMLElement
            ? document.activeElement.dataset.focusKey
            : undefined;

    const { locale, t } = getDictionary(current.locale);
    document.documentElement.lang = locale;
    root.tabIndex = -1;

    const ageSpan = h("span", "footer-age", formatAge(current.updatedUnixMs, t));
    ageSpan.id = "updated-label";

    const refreshBtn = h(
        "button",
        scanning ? "footer-refresh-btn is-spinning" : "footer-refresh-btn",
    );
    refreshBtn.type = "button";
    refreshBtn.disabled = scanning;
    refreshBtn.dataset.focusKey = "footerRefresh";
    refreshBtn.title = t.refreshNowAria;
    refreshBtn.setAttribute("aria-label", t.refreshNowAria);
    refreshBtn.append(svgIcon(refreshIconMarkup()));
    refreshBtn.addEventListener("click", () => {
        if (scanning) return;
        scanning = true;
        errorBanner = null;
        render();
        void commands
            .refreshNow()
            .then((snap) => {
                scanning = false;
                applySnapshot(snap);
            })
            .catch(() => {
                scanning = false;
                render();
            });
    });

    const footer = h("footer", "flyout-footer", ageSpan, refreshBtn);

    const liveRegion = h("div", "sr-only", liveAnnouncement);
    liveRegion.setAttribute("aria-live", "polite");

    const children: HTMLElement[] = [liveRegion, header(current, t)];
    if (errorBanner) {
        const alertBox = h("div", "inline-alert", errorBanner);
        alertBox.setAttribute("role", "alert");
        children.push(alertBox);
    }
    if (settingsOpen) children.push(settingsPanel(current, t));
    if (current.updateAvailable) children.push(updateBannerSection(current.updateAvailable, t));
    if (current.providers.length === 0) {
        children.push(emptyStateSection(t));
    } else {
        children.push(...current.providers.map((p) => providerSection(p, t)));
    }
    children.push(footer);
    root.replaceChildren(...children);

    if (activeFocusKey) {
        const restored = root.querySelector<HTMLElement>(
            `[data-focus-key="${CSS.escape(activeFocusKey)}"]`,
        );
        restored?.focus();
    }
}

function refreshAge(): void {
    const label = document.getElementById("updated-label");
    if (label && current) {
        const { t } = getDictionary(current.locale);
        label.textContent = formatAge(current.updatedUnixMs, t);
    }
}

function setupPointerSpotlight(): void {
    const body = document.body;
    body.addEventListener("pointermove", (event) => {
        body.style.setProperty("--qp-pointer-x", `${event.clientX}px`);
        body.style.setProperty("--qp-pointer-y", `${event.clientY}px`);
        body.style.setProperty("--qp-pointer-active", "1");
    });
    body.addEventListener("pointerleave", () => {
        body.style.setProperty("--qp-pointer-active", "0");
    });
}

async function main(): Promise<void> {
    setupPointerSpotlight();
    window.addEventListener("blur", () => {
        lastBlurredAt = Date.now();
    });
    window.addEventListener("focus", () => {
        if (Date.now() - lastBlurredAt > 120) {
            triggerRevealAnimation();
            root.focus({ preventScroll: true });
        }
    });
    document.addEventListener("keydown", (event) => {
        if (event.key === "Escape") {
            if (settingsOpen) {
                settingsOpen = false;
                void commands.setFlyoutSettingsOpen(false).catch(() => undefined);
                render();
                return;
            }
            void commands.hideFlyout().catch(() => undefined);
        }
    });
    setInterval(refreshAge, 1000);
    await events.appSnapshot.listen((event) => applySnapshot(event.payload));
    await events.themeTokens.listen((event) => applyThemeTokens(event.payload));
    applySnapshot(await commands.getSnapshot());
}

void main();
