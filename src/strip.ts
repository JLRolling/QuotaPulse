import "./styles/clear-glass.css";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { commands, events, type AppSnapshot, type ProviderSnapshot } from "./bindings";
import { clampPercent, formatPercent } from "./dom";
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

function renderQuotaSlot(provider: ProviderSnapshot): HTMLElement {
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

    const slot = el("div", cls.join(" "));
    const head = el("div", "slot-head");
    const iconWrap = svgIcon(providerIconMarkup(provider.id), "slot-icon");
    if (provider.attention === "needsInput") {
        iconWrap.appendChild(el("span", "attention-dot"));
    }
    head.append(iconWrap, el("span", "slot-percent", formatPercent(provider.primaryPercent)));

    const bars = el("div", "slot-bars");
    const shortBar = el("div", "micro-bar bar-short");
    const shortFill = el("div", "bar-fill");
    shortFill.style.width = `${clampPercent(provider.primaryPercent)}%`;
    shortBar.appendChild(shortFill);

    const weeklyBar = el("div", "micro-bar bar-weekly");
    const weeklyFill = el("div", "bar-fill");
    weeklyFill.style.width = `${clampPercent(provider.weeklyPercent)}%`;
    weeklyBar.appendChild(weeklyFill);

    const p5Sev = quotaSeverity(provider.primaryPercent);
    if (p5Sev === "warning") shortBar.classList.add("is-warning");
    if (p5Sev === "exhausted") shortBar.classList.add("is-exhausted");

    bars.append(shortBar, weeklyBar);
    slot.append(head, bars);
    return slot;
}

function renderActivitySlot(provider: ProviderSnapshot): HTMLElement {
    const cls = ["slot", "slot-activity"];
    if (provider.attention === "working") cls.push("is-working");
    const slot = el("div", cls.join(" "));
    const iconWrap = svgIcon(providerIconMarkup(provider.id), "slot-icon");
    if (provider.attention === "needsInput") {
        iconWrap.appendChild(el("span", "attention-dot"));
    }
    slot.appendChild(iconWrap);
    return slot;
}

let lastStripRenderKey: string | null = null;

function stripRenderKey(snapshot: AppSnapshot): string {
    return snapshot.providers
        .map((p) =>
            [
                p.id,
                p.displayMode,
                p.attention,
                p.primaryPercent ?? "",
                p.weeklyPercent ?? "",
            ].join(":"),
        )
        .join("|");
}

function renderStrip(root: HTMLElement, snapshot: AppSnapshot): void {
    applyThemeTokens(snapshot.theme);
    const key = stripRenderKey(snapshot);
    if (key === lastStripRenderKey) {
        return;
    }
    lastStripRenderKey = key;

    const frag = document.createDocumentFragment();

    if (snapshot.providers.length === 0) {
        const empty = el("div", "slot slot-empty");
        empty.append(svgIcon(providerIconMarkup("claudeCode"), "slot-icon"), el("span", "slot-percent", "QP"));
        frag.appendChild(empty);
    } else {
        for (const provider of snapshot.providers) {
            frag.appendChild(
                provider.displayMode === "activity"
                    ? renderActivitySlot(provider)
                    : renderQuotaSlot(provider),
            );
        }
    }

    root.replaceChildren(frag);
}

function setupStripInteraction(): void {
    const body = document.body;
    let startX = 0;
    let startY = 0;
    let tracking = false;
    let dragged = false;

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
        tracking = false;
        dragged = false;
        if (wasClick) {
            void commands.toggleFlyout().catch(() => undefined);
        }
    });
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
