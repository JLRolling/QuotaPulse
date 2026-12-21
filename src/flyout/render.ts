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
const boundScrollContainers = new WeakSet<HTMLElement>();

function syncScrollEdges(el: HTMLElement): void {
    const canScroll = el.scrollHeight > el.clientHeight + 2;
    el.classList.toggle("has-scroll-top", canScroll && el.scrollTop > 2);
    el.classList.toggle(
        "has-scroll-bottom",
        canScroll && el.scrollTop + el.clientHeight < el.scrollHeight - 2,
    );
}

function bindScrollFadeObserver(el: HTMLElement): void {
    if (boundScrollContainers.has(el)) return;
    boundScrollContainers.add(el);
    el.addEventListener("scroll", () => syncScrollEdges(el), { passive: true });
    el.addEventListener("transitionend", () => syncScrollEdges(el));
    if (typeof ResizeObserver === "function") {
        const ro = new ResizeObserver(() => syncScrollEdges(el));
        ro.observe(el);
    }
}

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
    bindScrollFadeObserver(scrollContainer);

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
                snapshot.detectedProviders.length > 0,
            ),
        );
    } else {
        const existingGridChildren = new Map<string, HTMLElement>();
        for (const el of existingScrollChildren.values()) {
            if (el.classList.contains("provider-activity-grid")) {
                for (const child of Array.from(el.children)) {
                    if (child instanceof HTMLElement && child.dataset.sectionKey) {
                        existingGridChildren.set(child.dataset.sectionKey, child);
                    }
                }
            }
        }

        let i = 0;
        while (i < snapshot.providers.length) {
            const p = snapshot.providers[i];
            const isBareActivity =
                p.displayMode === "activity" && (p.detailLabel ?? "").trim().length === 0;
            if (isBareActivity) {
                const run = [p];
                let j = i + 1;
                while (
                    j < snapshot.providers.length &&
                    snapshot.providers[j].displayMode === "activity" &&
                    (snapshot.providers[j].detailLabel ?? "").trim().length === 0
                ) {
                    run.push(snapshot.providers[j]);
                    j += 1;
                }
                if (run.length >= 2) {
                    const gridKey = `activityGrid:${run[0].id}`;
                    const grid =
                        existingScrollChildren.get(gridKey) ?? h("div", "provider-activity-grid");
                    grid.dataset.sectionKey = gridKey;
                    const gridCards = run.map((item) => {
                        const secKey = `provider:${item.id}`;
                        return syncProviderSection(
                            existingScrollChildren.get(secKey) ?? existingGridChildren.get(secKey),
                            item,
                            locale,
                            t,
                            onRender,
                            true,
                        );
                    });
                    reconcileChildren(grid, gridCards);
                    scrollChildren.push(grid);
                    i = j;
                    continue;
                }
            }
            const secKey = `provider:${p.id}`;
            scrollChildren.push(
                syncProviderSection(
                    existingScrollChildren.get(secKey) ?? existingGridChildren.get(secKey),
                    p,
                    locale,
                    t,
                    onRender,
                    false,
                ),
            );
            i += 1;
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
    syncScrollEdges(scrollContainer);
}

export function refreshAge(): void {
    const label = document.getElementById("updated-label");
    if (label && flyoutState.current) {
        const { t } = getDictionary(flyoutState.current.locale);
        setTextIfChanged(label, formatAge(flyoutState.current.updatedUnixMs, t));
    }
}
