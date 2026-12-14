import { commands, events } from "./bindings";
import type { AppSnapshot_Serialize, ProviderSnapshot_Serialize, QuotaWindow_Serialize } from "./bindings";
import { clampPercent, formatPercent, h, svgIcon } from "./dom";
import { gearIconMarkup, providerIconMarkup } from "./icons";
import { applyThemeTokens } from "./theme";

const root = document.getElementById("flyout-root") as HTMLElement;
let current: AppSnapshot_Serialize | null = null;
let settingsOpen = false;

function formatAge(updatedUnixMs: number | null): string {
    if (updatedUnixMs === null) return "Waiting for data";
    const seconds = Math.max(0, Math.floor((Date.now() - updatedUnixMs) / 1000));
    if (seconds < 5) return "Just now";
    if (seconds < 60) return `Updated ${seconds}s ago`;
    return `Updated ${Math.floor(seconds / 60)}m ago`;
}

function statusTag(provider: ProviderSnapshot_Serialize): HTMLElement {
    switch (provider.attention) {
        case "needsInput":
            return h("span", "status status-attention", "Needs input");
        case "working":
            return h("span", "status status-working", h("span", "working-dot"), "Working");
        default:
            return h("span", "status status-muted", "Idle");
    }
}

function quotaRow(window: QuotaWindow_Serialize): HTMLElement {
    const fill = h("div", "bar-fill");
    fill.style.width = `${clampPercent(window.usedPercent) ?? 0}%`;
    const barClass = window.kind === "short" ? "bar-short" : "bar-weekly";
    return h(
        "div",
        "quota-row",
        h("span", "quota-label", window.label),
        h("span", "quota-percent", formatPercent(window.usedPercent)),
        h("div", `flat-bar ${barClass}`, fill),
        h("span", "quota-reset", window.resetsLabel),
    );
}

function focusProvider(provider: ProviderSnapshot_Serialize): void {
    void commands.focusProvider(provider.id).catch(() => undefined);
}

function providerSection(provider: ProviderSnapshot_Serialize): HTMLElement {
    const sectionClass = provider.attention === "working" ? "provider provider-working" : "provider";
    const section = h(
        "section",
        sectionClass,
        h(
            "div",
            "provider-head",
            h("div", "provider-title", svgIcon(providerIconMarkup(provider.id)), h("span", "provider-name", provider.name)),
            statusTag(provider),
        ),
        ...provider.windows.map(quotaRow),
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

function checkbox(label: string, checked: boolean, onChange: (enabled: boolean) => void): HTMLElement {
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

function toggleSetting(action: (enabled: boolean) => Promise<AppSnapshot_Serialize>, enabled: boolean): void {
    void action(enabled).then(applySnapshot).catch(() => undefined);
}

function settingsPanel(snapshot: AppSnapshot_Serialize): HTMLElement {
    return h(
        "div",
        "settings",
        checkbox("Start with Windows", snapshot.settings.autostartEnabled, (enabled) =>
            toggleSetting((value) => commands.setAutostart(value), enabled),
        ),
        checkbox("Claude Code status & input hooks", snapshot.settings.claudeHooksEnabled, (enabled) =>
            toggleSetting((value) => commands.setClaudeHooks(value), enabled),
        ),
    );
}

function header(snapshot: AppSnapshot_Serialize): HTMLElement {
    const gear = h("button", "gear-button");
    gear.type = "button";
    gear.title = "Settings";
    gear.setAttribute("aria-label", "Settings");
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
        h("div", "flyout-meta", h("span", "detected", `${snapshot.detectedCount} detected`), gear),
    );
}

function render(): void {
    if (current === null) return;
    const footer = h("footer", "flyout-footer", formatAge(current.updatedUnixMs));
    footer.id = "updated-label";
    const children: HTMLElement[] = [header(current)];
    if (settingsOpen) children.push(settingsPanel(current));
    children.push(...current.providers.map(providerSection), footer);
    root.replaceChildren(...children);
}

function refreshAge(): void {
    const label = document.getElementById("updated-label");
    if (label && current) label.textContent = formatAge(current.updatedUnixMs);
}

async function main(): Promise<void> {
    document.addEventListener("keydown", (event) => {
        if (event.key === "Escape") void commands.hideFlyout().catch(() => undefined);
    });
    setInterval(refreshAge, 1000);
    await events.appSnapshot.listen((event) => applySnapshot(event.payload));
    await events.themeTokens.listen((event) => applyThemeTokens(event.payload));
    applySnapshot(await commands.getSnapshot());
}

void main();
