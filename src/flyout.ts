import { commands, events } from "./bindings";
import type {
    AppSnapshot_Serialize,
    ProviderSnapshot_Serialize,
    QuotaWindow_Serialize,
} from "./bindings";
import { clampPercent, formatPercent, h, svgIcon } from "./dom";
import { getDictionary, type UiDictionary } from "./i18n";
import { emptyStateIconMarkup, gearIconMarkup, providerIconMarkup } from "./icons";
import { applyThemeTokens } from "./theme";

const root = document.getElementById("flyout-root") as HTMLElement;
let current: AppSnapshot_Serialize | null = null;
let settingsOpen = false;
let scanning = false;
let lastBlurredAt = 0;

function formatAge(updatedUnixMs: number | null, t: UiDictionary): string {
    if (updatedUnixMs === null) return t.waitingForData;
    const seconds = Math.max(0, Math.floor((Date.now() - updatedUnixMs) / 1000));
    if (seconds < 5) return t.justNow;
    if (seconds < 60) return t.updatedSeconds(seconds);
    return t.updatedMinutes(Math.floor(seconds / 60));
}

function statusTag(provider: ProviderSnapshot_Serialize, t: UiDictionary): HTMLElement {
    switch (provider.attention) {
        case "needsInput":
            return h("span", "status status-attention", t.status.needsInput);
        case "working":
            return h("span", "status status-working", h("span", "working-dot"), t.status.working);
        default:
            return h("span", "status status-muted", t.status.idle);
    }
}

function quotaRow(window: QuotaWindow_Serialize, t: UiDictionary): HTMLElement {
    const fill = h("div", "bar-fill");
    fill.style.width = `${clampPercent(window.usedPercent) ?? 0}%`;
    const barClass = window.kind === "short" ? "bar-short" : "bar-weekly";
    return h(
        "div",
        "quota-row",
        h("span", "quota-label", t.windowLabel(window.label)),
        h("span", "quota-percent", formatPercent(window.usedPercent)),
        h("div", `flat-bar ${barClass}`, fill),
        h("span", "quota-reset", t.resetLabel(window.resetsLabel)),
    );
}

function focusProvider(provider: ProviderSnapshot_Serialize): void {
    void commands.focusProvider(provider.id).catch(() => undefined);
}

function providerSection(provider: ProviderSnapshot_Serialize, t: UiDictionary): HTMLElement {
    const sectionClass =
        provider.attention === "working" ? "provider provider-working" : "provider";
    const section = h(
        "section",
        sectionClass,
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
    section.tabIndex = 0;
    section.setAttribute("role", "button");
    section.addEventListener("click", () => focusProvider(provider));
    section.addEventListener("keydown", (event) => {
        if (event.key === "Enter" || event.key === " ") {
            event.preventDefault();
            focusProvider(provider);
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
    refreshButton.addEventListener("click", () => {
        if (scanning) return;
        scanning = true;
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
    label: string,
    checked: boolean,
    onChange: (enabled: boolean) => void,
): HTMLElement {
    const input = h("input");
    input.type = "checkbox";
    input.checked = checked;
    input.addEventListener("change", () => onChange(input.checked));
    return h("label", "setting", input, h("span", undefined, label));
}

function applySnapshot(snapshot: AppSnapshot_Serialize): void {
    applyThemeTokens(snapshot.theme);
    current = snapshot;
    render();
}

function toggleSetting(
    action: (enabled: boolean) => Promise<AppSnapshot_Serialize>,
    enabled: boolean,
): void {
    void action(enabled).then(applySnapshot).catch(() => undefined);
}

function settingsPanel(snapshot: AppSnapshot_Serialize, t: UiDictionary): HTMLElement {
    return h(
        "div",
        "settings",
        checkbox(t.autostartLabel, snapshot.settings.autostartEnabled, (enabled) =>
            toggleSetting((value) => commands.setAutostart(value), enabled),
        ),
        checkbox(t.claudeHooksLabel, snapshot.settings.claudeHooksEnabled, (enabled) =>
            toggleSetting((value) => commands.setClaudeHooks(value), enabled),
        ),
    );
}

function header(snapshot: AppSnapshot_Serialize, t: UiDictionary): HTMLElement {
    const gear = h("button", "gear-button");
    gear.type = "button";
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
    root.classList.remove("is-reentering");
    void root.offsetWidth;
    root.classList.add("is-reentering");
}

function render(): void {
    if (current === null) return;
    const { locale, t } = getDictionary(current.locale);
    document.documentElement.lang = locale;
    const footer = h("footer", "flyout-footer", formatAge(current.updatedUnixMs, t));
    footer.id = "updated-label";
    const children: HTMLElement[] = [header(current, t)];
    if (settingsOpen) children.push(settingsPanel(current, t));
    if (current.providers.length === 0) {
        children.push(emptyStateSection(t));
    } else {
        children.push(...current.providers.map((p) => providerSection(p, t)));
    }
    children.push(footer);
    root.replaceChildren(...children);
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
