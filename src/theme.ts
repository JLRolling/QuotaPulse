import type { ThemeTokens } from "./bindings";

const appliedThemes = new WeakMap<HTMLElement, string>();

function themeSignature(tokens: ThemeTokens): string {
    return [
        tokens.isDark ? "1" : "0",
        tokens.surfaceBg,
        tokens.borderColor,
        tokens.textPrimary,
        tokens.textMuted,
        tokens.accentHex,
        tokens.accentMutedHex,
        tokens.attentionHex,
        tokens.dangerHex,
    ].join("|");
}

export function applyThemeTokens(
    tokens: ThemeTokens,
    root: HTMLElement = document.documentElement,
): boolean {
    const sig = themeSignature(tokens);
    if (appliedThemes.get(root) === sig) {
        return false;
    }
    appliedThemes.set(root, sig);

    const style = root.style;
    style.setProperty("--qp-surface", tokens.surfaceBg);
    style.setProperty("--qp-border", tokens.borderColor);
    style.setProperty("--qp-text", tokens.textPrimary);
    style.setProperty("--qp-muted", tokens.textMuted);
    style.setProperty("--qp-accent", tokens.accentHex);
    style.setProperty("--qp-accent-muted", tokens.accentMutedHex);
    style.setProperty("--qp-attention", tokens.attentionHex);
    style.setProperty("--qp-warning", tokens.attentionHex);
    style.setProperty("--qp-danger", tokens.dangerHex);
    root.dataset.theme = tokens.isDark ? "dark" : "light";
    return true;
}
