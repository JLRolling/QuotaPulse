import { commands, events } from "../bindings";
import { applyThemeTokens } from "../theme";
import { applySnapshot, refreshAge, renderFlyout } from "./render";
import { flyoutState } from "./state";

function triggerRevealAnimation(root: HTMLElement): void {
    root.style.animation = "none";
    void root.offsetWidth;
    root.style.animation = "";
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

export async function startFlyout(): Promise<void> {
    if (navigator.userAgent.includes("Linux")) {
        document.body.classList.add("platform-linux");
    }
    const root = document.getElementById("flyout-root") as HTMLElement;
    setupPointerSpotlight();

    window.addEventListener("blur", () => {
        flyoutState.lastBlurredAt = Date.now();
    });
    window.addEventListener("focus", () => {
        const blurredAt = flyoutState.lastBlurredAt;
        if (blurredAt > 0 && Date.now() - blurredAt > 120) {
            flyoutState.lastBlurredAt = 0;
            triggerRevealAnimation(root);
            root.focus({ preventScroll: true });
        }
    });
    document.addEventListener("keydown", (event) => {
        if (event.key === "Escape") {
            if (flyoutState.settingsOpen) {
                flyoutState.settingsOpen = false;
                void commands.setFlyoutSettingsOpen(false).catch(() => undefined);
                renderFlyout(root);
                return;
            }
            void commands.hideFlyout().catch(() => undefined);
        }
    });

    setInterval(refreshAge, 1000);
    await events.appSnapshot.listen((event) => applySnapshot(root, event.payload));
    await events.themeTokens.listen((event) => applyThemeTokens(event.payload));
    applySnapshot(root, await commands.getSnapshot());
}
