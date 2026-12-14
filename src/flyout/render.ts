import type { AppSnapshot_Serialize, ProviderId } from "../bindings";
import { h } from "../dom";
import { getDictionary } from "../i18n";
import { applyThemeTokens } from "../theme";
import {
    emptyStateSection,
    footerSection,
    formatAge,
    headerSection,
    providerSection,
    settingsPanel,
    updateBannerSection,
} from "./sections";
import { flyoutState } from "./state";

export function applySnapshot(root: HTMLElement, snapshot: AppSnapshot_Serialize): void {
    applyThemeTokens(snapshot.theme);
    const { t } = getDictionary(snapshot.locale);
    const announcements: string[] = [];
    const nextMap = new Map<ProviderId, string>();
    for (const p of snapshot.providers) {
        nextMap.set(p.id, p.attention);
        if (p.attention === "needsInput" && flyoutState.previousAttention.get(p.id) !== "needsInput") {
            announcements.push(`${p.name}: ${t.status.needsInput}`);
        }
    }
    flyoutState.previousAttention = nextMap;
    if (announcements.length > 0) {
        flyoutState.liveAnnouncement = announcements.join(". ");
    }
    flyoutState.current = snapshot;
    renderFlyout(root);
}

export function renderFlyout(root: HTMLElement): void {
    const snapshot = flyoutState.current;
    if (snapshot === null) return;

    const activeFocusKey =
        document.activeElement instanceof HTMLElement
            ? document.activeElement.dataset.focusKey
            : undefined;

    const { locale, t } = getDictionary(snapshot.locale);
    document.documentElement.lang = locale;
    root.tabIndex = -1;

    const onRender = (): void => renderFlyout(root);
    const onApplySnapshot = (next: AppSnapshot_Serialize): void => applySnapshot(root, next);

    const liveRegion = h("div", "sr-only", flyoutState.liveAnnouncement);
    liveRegion.setAttribute("aria-live", "polite");

    const children: HTMLElement[] = [liveRegion, headerSection(snapshot, t, onRender)];
    if (flyoutState.errorBanner) {
        const alertBox = h("div", "inline-alert", flyoutState.errorBanner);
        alertBox.setAttribute("role", "alert");
        children.push(alertBox);
    }
    if (flyoutState.settingsOpen) {
        children.push(settingsPanel(snapshot, t, onApplySnapshot, onRender));
    }
    if (snapshot.updateAvailable) {
        children.push(updateBannerSection(snapshot.updateAvailable, t, onRender));
    }
    if (snapshot.providers.length === 0) {
        children.push(emptyStateSection(t, onApplySnapshot, onRender));
    } else {
        children.push(...snapshot.providers.map((p) => providerSection(p, locale, t, onRender)));
    }
    children.push(footerSection(snapshot, t, onApplySnapshot, onRender));
    root.replaceChildren(...children);

    if (activeFocusKey) {
        const restored = root.querySelector<HTMLElement>(
            `[data-focus-key="${CSS.escape(activeFocusKey)}"]`,
        );
        restored?.focus();
    }
}

export function refreshAge(): void {
    const label = document.getElementById("updated-label");
    if (label && flyoutState.current) {
        const { t } = getDictionary(flyoutState.current.locale);
        label.textContent = formatAge(flyoutState.current.updatedUnixMs, t);
    }
}
