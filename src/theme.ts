import type { ThemeTokens } from "./bindings";

export function applyThemeTokens(tokens: ThemeTokens): void {
    const style = document.documentElement.style;
    style.setProperty("--qp-surface", tokens.surfaceBg);
    style.setProperty("--qp-border", tokens.borderColor);
    style.setProperty("--qp-text", tokens.textPrimary);
    style.setProperty("--qp-muted", tokens.textMuted);
    style.setProperty("--qp-accent", tokens.accentHex);
    style.setProperty("--qp-accent-muted", tokens.accentMutedHex);
    style.setProperty("--qp-attention", tokens.attentionHex);
    style.setProperty("--qp-warning", tokens.attentionHex);
    style.setProperty("--qp-danger", tokens.dangerHex);
    document.documentElement.dataset.theme = tokens.isDark ? "dark" : "light";
}
