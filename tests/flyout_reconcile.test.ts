import test from "node:test";
import assert from "node:assert/strict";

import type { ThemeTokens } from "../src/bindings.ts";
import { reconcileChildren } from "../src/flyout/reconcile.ts";
import { applyThemeTokens } from "../src/theme.ts";

interface FakeNode {
    key: string;
    removedCount: number;
    parent: FakeParent | null;
    remove(): void;
}

class FakeParent {
    children: FakeNode[] = [];
    insertCalls = 0;

    insertBefore(node: FakeNode, refNode: FakeNode | null): FakeNode {
        this.insertCalls += 1;
        const oldIdx = this.children.indexOf(node);
        if (oldIdx !== -1) {
            this.children.splice(oldIdx, 1);
        }
        if (refNode === null) {
            this.children.push(node);
        } else {
            const refIdx = this.children.indexOf(refNode);
            if (refIdx === -1) {
                this.children.push(node);
            } else {
                this.children.splice(refIdx, 0, node);
            }
        }
        node.parent = this;
        return node;
    }
}

function makeNode(key: string): FakeNode {
    const node: FakeNode = {
        key,
        removedCount: 0,
        parent: null,
        remove() {
            this.removedCount += 1;
            if (this.parent) {
                const idx = this.parent.children.indexOf(this);
                if (idx !== -1) {
                    this.parent.children.splice(idx, 1);
                }
                this.parent = null;
            }
        },
    };
    return node;
}

test("applyThemeTokens skips redundant style mutations when tokens are unchanged", () => {
    let setCount = 0;
    const fakeRoot = {
        style: {
            setProperty(_name: string, _val: string) {
                setCount += 1;
            },
        },
        dataset: {} as Record<string, string>,
    } as unknown as HTMLElement;

    const tokens: ThemeTokens = {
        isDark: true,
        accentHex: "#60cdff",
        accentMutedHex: "rgba(96, 205, 255, 0.45)",
        surfaceBg: "rgba(32, 32, 36, 0.35)",
        borderColor: "rgba(255, 255, 255, 0.18)",
        textPrimary: "#ffffff",
        textMuted: "rgba(255, 255, 255, 0.62)",
        attentionHex: "#f0b85a",
        dangerHex: "#ef4444",
    };

    const firstChanged = applyThemeTokens(tokens, fakeRoot);
    assert.equal(firstChanged, true);
    assert.ok(setCount > 0);
    const afterFirst = setCount;

    const secondChanged = applyThemeTokens({ ...tokens }, fakeRoot);
    assert.equal(secondChanged, false);
    assert.equal(setCount, afterFirst);

    const thirdChanged = applyThemeTokens({ ...tokens, accentHex: "#ff9900" }, fakeRoot);
    assert.equal(thirdChanged, true);
    assert.ok(setCount > afterFirst);
});

test("reconcileChildren performs zero DOM moves when existing nodes stay in order", () => {
    const parent = new FakeParent();
    const header = makeNode("header");
    const settings = makeNode("settings");
    const claude = makeNode("provider:claudeCode");
    const footer = makeNode("footer");

    reconcileChildren(parent, [header, settings, claude, footer]);
    assert.deepEqual(
        parent.children.map((c) => c.key),
        ["header", "settings", "provider:claudeCode", "footer"],
    );

    parent.insertCalls = 0;
    reconcileChildren(parent, [header, settings, claude, footer]);
    assert.equal(parent.insertCalls, 0);
    assert.equal(settings.removedCount, 0);
    assert.equal(claude.removedCount, 0);

    // Collapsing settings only removes settings without remounting header/claude/footer.
    reconcileChildren(parent, [header, claude, footer]);
    assert.equal(settings.removedCount, 1);
    assert.equal(parent.insertCalls, 0);
    assert.deepEqual(
        parent.children.map((c) => c.key),
        ["header", "provider:claudeCode", "footer"],
    );
});
