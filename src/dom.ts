type Child = Node | string | null | undefined | false;

export function h<K extends keyof HTMLElementTagNameMap>(
    tag: K,
    className?: string,
    ...children: Child[]
): HTMLElementTagNameMap[K] {
    const node = document.createElement(tag);
    if (className) node.className = className;
    for (const child of children) {
        if (child === null || child === undefined || child === false) continue;
        node.append(child);
    }
    return node;
}

export function svgIcon(markup: string, className = "icon"): HTMLSpanElement {
    const span = h("span", className);
    span.innerHTML = markup;
    return span;
}

export function clampPercent(value: number | null | undefined): number | null {
    if (value === null || value === undefined || Number.isNaN(value)) return null;
    return Math.min(100, Math.max(0, value));
}

export function formatPercent(value: number | null | undefined): string {
    const clamped = clampPercent(value);
    return clamped === null ? "--" : `${Math.round(clamped)}%`;
}
