import { commands, events } from "../bindings";
import { applyThemeTokens } from "../theme";
import { applySnapshot, refreshAge, renderFlyout } from "./render";
import { flyoutState } from "./state";

let activeRevealAnimation: Animation | null = null;
const prefersReducedMotion = (): boolean =>
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;

function triggerRevealAnimation(root: HTMLElement): void {
    if (prefersReducedMotion() || typeof root.animate !== "function") {
        return;
    }
    activeRevealAnimation?.cancel();
    activeRevealAnimation = root.animate(
        [
            { opacity: 0, transform: "translateY(6px)" },
            { opacity: 1, transform: "translateY(0)" },
        ],
        {
            duration: 200,
            easing: "cubic-bezier(0.16, 1, 0.3, 1)",
            fill: "both",
        },
    );
}

function setupPointerSpotlight(): void {
    const body = document.body;
    const spotlight = document.createElement("div");
    spotlight.className = "pointer-spotlight";
    spotlight.setAttribute("aria-hidden", "true");
    body.prepend(spotlight);

    let rafId = 0;
    let nextX = -300;
    let nextY = -300;

    const flush = (): void => {
        rafId = 0;
        spotlight.style.transform = `translate3d(${nextX}px, ${nextY}px, 0)`;
    };

    body.addEventListener("pointermove", (event) => {
        nextX = event.clientX;
        nextY = event.clientY;
        spotlight.classList.add("is-active");
        if (rafId === 0) {
            rafId = requestAnimationFrame(flush);
        }
    });
    body.addEventListener("pointerleave", () => {
        spotlight.classList.remove("is-active");
    });
}

export async function startFlyout(): Promise<void> {
    if (navigator.userAgent.includes("Linux")) {
        document.body.classList.add("platform-linux");
    }
    const root = document.getElementById("flyout-root") as HTMLElement;
    setupPointerSpotlight();

    let ageTimer: number | null = null;
    const syncVisibilityState = (): void => {
        const hidden = document.hidden;
        document.body.classList.toggle("is-hidden", hidden);
        if (hidden) {
            if (ageTimer !== null) {
                window.clearInterval(ageTimer);
                ageTimer = null;
            }
        } else {
            refreshAge();
            if (ageTimer === null) {
                ageTimer = window.setInterval(refreshAge, 1000);
            }
        }
    };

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
    document.addEventListener("visibilitychange", syncVisibilityState);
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

    syncVisibilityState();
    void commands.setFlyoutSettingsOpen(false).catch(() => undefined);
    await events.appSnapshot.listen((event) => applySnapshot(root, event.payload));
    await events.themeTokens.listen((event) => applyThemeTokens(event.payload));
    applySnapshot(root, await commands.getSnapshot());
}
