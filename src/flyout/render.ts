import type { AppSnapshot_Serialize, ProviderId } from "../bindings";
import { h } from "../dom";
import { getDictionary } from "../i18n";
import { applyThemeTokens } from "../theme";
import { reconcileChildren, setTextIfChanged } from "./reconcile";
import {
    formatAge,
    syncEmptyStateSection,
    syncFooterSection,
    syncHeaderSection,
    syncProviderSection,
    syncSettingsPanel,
    syncUpdateBannerSection,
} from "./sections";
import { flyoutState } from "./state";

let lastRenderedSettingsOpen = false;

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
    } else if (!snapshot.providers.some((p) => p.attention === "needsInput")) {
        flyoutState.liveAnnouncement = "";
    }
    flyoutState.current = snapshot;
    renderFlyout(root);
}

export function renderFlyout(root: HTMLElement): void {
    const snapshot = flyoutState.current;
    if (snapshot === null) return;

    const { locale, t } = getDictionary(snapshot.locale);
    if (document.documentElement.lang !== locale) {
        document.documentElement.lang = locale;
    }
    if (root.tabIndex !== -1) {
        root.tabIndex = -1;
    }

    const existing = new Map<string, HTMLElement>();
    for (const child of Array.from(root.children)) {
        if (child instanceof HTMLElement && child.dataset.sectionKey) {
            existing.set(child.dataset.sectionKey, child);
        }
    }

    const existingScroll = existing.get("scroll");
    const existingScrollChildren = new Map<string, HTMLElement>();
    if (existingScroll) {
        for (const child of Array.from(existingScroll.children)) {
            if (child instanceof HTMLElement && child.dataset.sectionKey) {
                existingScrollChildren.set(child.dataset.sectionKey, child);
            }
        }
    }

    const onRender = (): void => renderFlyout(root);
    const onApplySnapshot = (next: AppSnapshot_Serialize): void => applySnapshot(root, next);

    let liveRegion = existing.get("live");
    if (!liveRegion) {
        liveRegion = h("div", "sr-only", flyoutState.liveAnnouncement);
        liveRegion.dataset.sectionKey = "live";
        liveRegion.setAttribute("aria-live", "polite");
    } else {
        setTextIfChanged(liveRegion, flyoutState.liveAnnouncement);
    }

    const scrollContainer = existingScroll ?? h("div", "flyout-scroll");
    scrollContainer.dataset.sectionKey = "scroll";

    const scrollChildren: HTMLElement[] = [];
    if (flyoutState.errorBanner) {
        let alertBox = existingScrollChildren.get("alert");
        if (!alertBox) {
            alertBox = h("div", "inline-alert", flyoutState.errorBanner);
            alertBox.dataset.sectionKey = "alert";
            alertBox.setAttribute("role", "alert");
        } else {
            setTextIfChanged(alertBox, flyoutState.errorBanner);
        }
        scrollChildren.push(alertBox);
    }
    scrollChildren.push(
        syncSettingsPanel(
            existingScrollChildren.get("settings"),
            snapshot,
            t,
            flyoutState.settingsOpen,
            onApplySnapshot,
            onRender,
        ),
    );
    if (flyoutState.settingsOpen && !lastRenderedSettingsOpen) {
        scrollContainer.scrollTop = 0;
    }
    lastRenderedSettingsOpen = flyoutState.settingsOpen;
    if (snapshot.updateAvailable) {
        scrollChildren.push(
            syncUpdateBannerSection(
                existingScrollChildren.get("updateBanner"),
                snapshot.updateAvailable,
                t,
                onRender,
            ),
        );
    }
    if (snapshot.providers.length === 0) {
        scrollChildren.push(
            syncEmptyStateSection(
                existingScrollChildren.get("emptyState"),
                t,
                onApplySnapshot,
                onRender,
            ),
        );
    } else {
        for (const p of snapshot.providers) {
            scrollChildren.push(
                syncProviderSection(
                    existingScrollChildren.get(`provider:${p.id}`),
                    p,
                    locale,
                    t,
                    onRender,
                ),
            );
        }
    }
    reconcileChildren(scrollContainer, scrollChildren);

    const children: HTMLElement[] = [
        liveRegion,
        syncHeaderSection(existing.get("header"), snapshot, t, onRender),
        scrollContainer,
        syncFooterSection(existing.get("footer"), snapshot, t, onApplySnapshot, onRender),
    ];

    reconcileChildren(root, children);
}

export function refreshAge(): void {
    const label = document.getElementById("updated-label");
    if (label && flyoutState.current) {
        const { t } = getDictionary(flyoutState.current.locale);
        setTextIfChanged(label, formatAge(flyoutState.current.updatedUnixMs, t));
    }
}
