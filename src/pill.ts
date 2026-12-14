import { commands, events } from "./bindings";
import type { AppSnapshot_Serialize, ProviderSnapshot_Serialize } from "./bindings";
import { clampPercent, formatPercent, h, svgIcon } from "./dom";
import { providerIconMarkup } from "./icons";
import { applyThemeTokens } from "./theme";

const root = document.getElementById("pill-root") as HTMLElement;

function microBar(className: string, percent: number | null | undefined): HTMLDivElement {
    const fill = h("div", "bar-fill");
    fill.style.width = `${clampPercent(percent) ?? 0}%`;
    return h("div", `micro-bar ${className}`, fill);
}

function renderSlot(provider: ProviderSnapshot_Serialize): HTMLElement {
    const icon = svgIcon(providerIconMarkup(provider.id), "slot-icon");
    if (provider.attention === "needsInput") icon.append(h("span", "attention-dot"));

    const slot = h(
        "div",
        "slot",
        h("div", "slot-head", icon, h("span", "slot-percent", formatPercent(provider.primaryPercent))),
        h(
            "div",
            "slot-bars",
            microBar("bar-short", provider.primaryPercent),
            microBar("bar-weekly", provider.weeklyPercent),
        ),
    );
    slot.title = provider.name;
    return slot;
}

function render(snapshot: AppSnapshot_Serialize): void {
    applyThemeTokens(snapshot.theme);
    root.replaceChildren(...snapshot.providers.map(renderSlot));
}

async function main(): Promise<void> {
    document.body.addEventListener("click", () => {
        void commands.toggleFlyout().catch(() => undefined);
    });
    await events.appSnapshot.listen((event) => render(event.payload));
    await events.themeTokens.listen((event) => applyThemeTokens(event.payload));
    render(await commands.getSnapshot());
}

void main();
