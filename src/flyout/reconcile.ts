export interface ElementLike {
    remove(): void;
}

export interface ParentLike<T extends ElementLike = ElementLike> {
    readonly children: ArrayLike<ElementLike>;
    insertBefore(node: NoInfer<T>, refNode: NoInfer<T> | null): unknown;
}

/**
 * Updates `root`'s direct children in place without unmounting nodes that stay in order.
 * Preserving mounted nodes prevents CSS reveal animations and transparent WebView surfaces
 * from flickering on periodic state refreshes.
 */
export function reconcileChildren<T extends ElementLike>(
    parent: ParentLike<T>,
    nextChildren: readonly T[],
): void {
    const keep = new Set<ElementLike>(nextChildren);
    const currentSnapshot: ElementLike[] = [];
    for (let i = 0; i < parent.children.length; i += 1) {
        currentSnapshot.push(parent.children[i]);
    }
    for (const child of currentSnapshot) {
        if (!keep.has(child)) {
            child.remove();
        }
    }
    for (let i = 0; i < nextChildren.length; i += 1) {
        const target = nextChildren[i];
        const currentAtIdx = i < parent.children.length ? parent.children[i] : null;
        if (currentAtIdx !== target) {
            parent.insertBefore(target, (currentAtIdx as T | null) ?? null);
        }
    }
}

export function setTextIfChanged(node: Element, text: string): void {
    if (node.textContent !== text) {
        node.textContent = text;
    }
}

export function setClassIfChanged(node: Element, className: string): void {
    if (node.className !== className) {
        node.className = className;
    }
}

export function setAttrIfChanged(node: Element, name: string, value: string): void {
    if (node.getAttribute(name) !== value) {
        node.setAttribute(name, value);
    }
}
