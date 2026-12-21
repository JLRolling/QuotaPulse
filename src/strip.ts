import "./styles/clear-glass.css";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { commands, events, type AppSnapshot, type ProviderSnapshot } from "./bindings";
import { clampPercent, formatPercent } from "./dom";
import { reconcileChildren, setClassIfChanged, setTextIfChanged } from "./flyout/reconcile";
import { formatResetClockTime, getDictionary } from "./i18n";
import { providerIconMarkup } from "./icons";
import { providerQuotaSeverity, quotaSeverity } from "./quotaStatus";
import { applyThemeTokens } from "./theme";

const DRAG_THRESHOLD_PX = 5;

function el<K extends keyof HTMLElementTagNameMap>(
    tag: K,
    className?: string,
    text?: string,
): HTMLElementTagNameMap[K] {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
}

function svgIcon(markup: string, className = "icon"): HTMLElement {
    const span = el("span", className);
    span.innerHTML = markup;
    return span;
}

function syncAttentionDot(iconWrap: HTMLElement, needsInput: boolean): void {
    const dot = iconWrap.querySelector(".attention-dot");
    if (needsInput && !dot) {
        iconWrap.appendChild(el("span", "attention-dot"));
    } else if (!needsInput && dot) {
        dot.remove();
    }
}

function syncQuotaSlot(existing: HTMLElement | undefined, provider: ProviderSnapshot): HTMLElement {
    const sev = providerQuotaSeverity({
        displayMode: provider.displayMode,
        primaryPercent: provider.primaryPercent ?? null,
        weeklyPercent: provider.weeklyPercent ?? null,
        windows: provider.windows.map((w) => ({
            ...w,
            usedPercent: w.usedPercent ?? null,
            resetsAtUnix: w.resetsAtUnix ?? null,
        })),
    });
    const cls = ["slot"];
    if (sev === "warning") cls.push("is-warning");
    if (sev === "exhausted") cls.push("is-exhausted");
    if (provider.attention === "working") cls.push("is-working");
    const slotClass = cls.join(" ");

    const p5Sev = quotaSeverity(provider.primaryPercent);
    const p5Class = [
        "micro-bar",
        "bar-short",
        p5Sev === "warning" ? "is-warning" : "",
        p5Sev === "exhausted" ? "is-exhausted" : "",
    ]
        .filter(Boolean)
        .join(" ");

    const p7Sev = quotaSeverity(provider.weeklyPercent);
    const p7Class = [
        "micro-bar",
        "bar-weekly",
        p7Sev === "warning" ? "is-warning" : "",
        p7Sev === "exhausted" ? "is-exhausted" : "",
    ]
        .filter(Boolean)
        .join(" ");

    const pctText = formatPercent(provider.primaryPercent);
    const shortWidth = `${clampPercent(provider.primaryPercent) ?? 0}%`;
    const weeklyWidth = `${clampPercent(provider.weeklyPercent) ?? 0}%`;
    const needsInput = provider.attention === "needsInput";

    if (existing && existing.dataset.slotKind === "quota") {
        const iconWrap = existing.querySelector<HTMLElement>(".slot-icon");
        const pctEl = existing.querySelector<HTMLElement>(".slot-percent");
        const shortBar = existing.querySelector<HTMLElement>(".bar-short");
        const shortFill = shortBar?.querySelector<HTMLElement>(".bar-fill");
        const weeklyBar = existing.querySelector<HTMLElement>(".bar-weekly");
        const weeklyFill = weeklyBar?.querySelector<HTMLElement>(".bar-fill");
        if (iconWrap && pctEl && shortBar && shortFill && weeklyBar && weeklyFill) {
            setClassIfChanged(existing, slotClass);
            syncAttentionDot(iconWrap, needsInput);
            setTextIfChanged(pctEl, pctText);
            setClassIfChanged(shortBar, p5Class);
            if (shortFill.style.width !== shortWidth) shortFill.style.width = shortWidth;
            setClassIfChanged(weeklyBar, p7Class);
            if (weeklyFill.style.width !== weeklyWidth) weeklyFill.style.width = weeklyWidth;
            return existing;
        }
    }

    const slot = el("div", slotClass);
    slot.dataset.slotKey = `provider:${provider.id}`;
    slot.dataset.slotKind = "quota";
    const head = el("div", "slot-head");
    const iconWrap = svgIcon(providerIconMarkup(provider.id), "slot-icon");
    syncAttentionDot(iconWrap, needsInput);
    head.append(iconWrap, el("span", "slot-percent", pctText));

    const bars = el("div", "slot-bars");
    const shortBar = el("div", p5Class);
    const shortFill = el("div", "bar-fill");
    shortFill.style.width = shortWidth;
    shortBar.appendChild(shortFill);

    const weeklyBar = el("div", p7Class);
    const weeklyFill = el("div", "bar-fill");
    weeklyFill.style.width = weeklyWidth;
    weeklyBar.appendChild(weeklyFill);

    bars.append(shortBar, weeklyBar);
    slot.append(head, bars);
    return slot;
}

function syncActivitySlot(
    existing: HTMLElement | undefined,
    provider: ProviderSnapshot,
): HTMLElement {
    const cls = ["slot", "slot-activity"];
    if (provider.attention === "working") cls.push("is-working");
    const slotClass = cls.join(" ");
    const needsInput = provider.attention === "needsInput";

    if (existing && existing.dataset.slotKind === "activity") {
        const iconWrap = existing.querySelector<HTMLElement>(".slot-icon");
        if (iconWrap) {
            setClassIfChanged(existing, slotClass);
            syncAttentionDot(iconWrap, needsInput);
            return existing;
        }
    }

    const slot = el("div", slotClass);
    slot.dataset.slotKey = `provider:${provider.id}`;
    slot.dataset.slotKind = "activity";
    const iconWrap = svgIcon(providerIconMarkup(provider.id), "slot-icon");
    syncAttentionDot(iconWrap, needsInput);
    slot.appendChild(iconWrap);
    return slot;
}

let lastStripRenderKey: string | null = null;

function stripRenderKey(snapshot: AppSnapshot): string {
    return snapshot.providers
        .map((p) => {
            const winSig = p.windows
                .map((w) => quotaSeverity(w.usedPercent ?? null))
                .join(",");
            return [
                p.id,
                p.displayMode,
                p.attention,
                p.primaryPercent ?? "",
                p.weeklyPercent ?? "",
                winSig,
            ].join(":");
        })
        .join("|");
}

function buildStripTooltip(snapshot: AppSnapshot): string {
    const { locale, t } = getDictionary(snapshot.locale);
    if (snapshot.providers.length === 0) {
        return snapshot.detectedProviders.length > 0 ? t.hiddenEmptyTitle : t.emptyTitle;
    }
    return snapshot.providers
        .map((p) => {
            if (p.displayMode === "quota") {
                const p5 = formatPercent(p.primaryPercent);
                const p7 = formatPercent(p.weeklyPercent);
                const shortWin = p.windows.find((w) => w.kind === "short");
                const clock = shortWin
                    ? formatResetClockTime(shortWin.resetsAtUnix ?? null, locale)
                    : null;
                return clock
                    ? `${p.name}: 5h ${p5} (${clock}) · 7d ${p7}`
                    : `${p.name}: 5h ${p5} · 7d ${p7}`;
            }
            const status = t.status[p.attention];
            return p.detailLabel ? `${p.name}: ${status} · ${p.detailLabel}` : `${p.name}: ${status}`;
        })
        .join("\n");
}

function renderStrip(root: HTMLElement, snapshot: AppSnapshot): void {
    applyThemeTokens(snapshot.theme);
    const tip = buildStripTooltip(snapshot);
    if (root.title !== tip) {
        root.title = tip;
    }
    const key = stripRenderKey(snapshot);
    if (key === lastStripRenderKey) {
        return;
    }
    lastStripRenderKey = key;

    const existing = new Map<string, HTMLElement>();
    for (const child of Array.from(root.children)) {
        if (child instanceof HTMLElement && child.dataset.slotKey) {
            existing.set(child.dataset.slotKey, child);
        }
    }

    const nextSlots: HTMLElement[] = [];
    if (snapshot.providers.length === 0) {
        let empty = existing.get("empty");
        if (!empty) {
            empty = el("div", "slot slot-empty");
            empty.dataset.slotKey = "empty";
            empty.dataset.slotKind = "empty";
            empty.append(
                svgIcon(providerIconMarkup("claudeCode"), "slot-icon"),
                el("span", "slot-percent", "QP"),
            );
        }
        nextSlots.push(empty);
    } else {
        for (const provider of snapshot.providers) {
            const slotKey = `provider:${provider.id}`;
            const prev = existing.get(slotKey);
            nextSlots.push(
                provider.displayMode === "activity"
                    ? syncActivitySlot(prev, provider)
                    : syncQuotaSlot(prev, provider),
            );
        }
    }

    reconcileChildren(root, nextSlots);
}

function setupStripInteraction(): void {
    const body = document.body;
    let startX = 0;
    let startY = 0;
    let tracking = false;
    let dragged = false;

    const resetDrag = (): void => {
        tracking = false;
        dragged = false;
    };

    body.addEventListener("pointerdown", (event) => {
        if (event.button !== 0) return;
        tracking = true;
        dragged = false;
        startX = event.screenX;
        startY = event.screenY;
    });

    body.addEventListener("pointermove", (event) => {
        if (!tracking || dragged) return;
        const dx = Math.abs(event.screenX - startX);
        const dy = Math.abs(event.screenY - startY);
        if (dx >= DRAG_THRESHOLD_PX || dy >= DRAG_THRESHOLD_PX) {
            dragged = true;
            tracking = false;
            void getCurrentWindow().startDragging().catch(() => undefined);
        }
    });

    body.addEventListener("pointerup", (event) => {
        if (event.button !== 0) return;
        const wasClick = tracking && !dragged;
        resetDrag();
        if (wasClick) {
            void commands.toggleFlyout().catch(() => undefined);
        }
    });

    body.addEventListener("pointercancel", resetDrag);
}

async function startStrip(): Promise<void> {
    if (navigator.userAgent.includes("Linux")) {
        document.body.classList.add("platform-linux");
    }
    const root = document.getElementById("pill-root") as HTMLElement;
    setupStripInteraction();

    await events.appSnapshot.listen((event) => renderStrip(root, event.payload));
    await events.themeTokens.listen((event) => applyThemeTokens(event.payload));
    renderStrip(root, await commands.getSnapshot());
}

void startStrip();
