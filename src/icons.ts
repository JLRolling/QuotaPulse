import type { ProviderId } from "./bindings";

const SVG_OPEN =
    '<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">';

function starburst(): string {
    const rays: string[] = [];
    for (let i = 0; i < 8; i++) {
        const angle = (i * Math.PI) / 4;
        const inner = i % 2 === 0 ? 1.6 : 2.2;
        const outer = i % 2 === 0 ? 7.2 : 6;
        const x1 = (8 + Math.sin(angle) * inner).toFixed(2);
        const y1 = (8 - Math.cos(angle) * inner).toFixed(2);
        const x2 = (8 + Math.sin(angle) * outer).toFixed(2);
        const y2 = (8 - Math.cos(angle) * outer).toFixed(2);
        rays.push(`<path d="M${x1} ${y1}L${x2} ${y2}"/>`);
    }
    return rays.join("");
}

const ICON_BODIES: Record<ProviderId, string> = {
    claudeCode: starburst(),
    antigravity: '<path d="M8 2L14 13.5H10.6L8 8.6L5.4 13.5H2Z"/>',
    codexCli: '<path d="M3.5 4.5L7 8L3.5 11.5"/><path d="M8.5 12H12.5"/>',
    geminiCli: '<path d="M8 1.5C8.4 5.2 10.8 7.6 14.5 8C10.8 8.4 8.4 10.8 8 14.5C7.6 10.8 5.2 8.4 1.5 8C5.2 7.6 7.6 5.2 8 1.5Z"/>',
    cursor: '<path d="M3 2L13 7.4L8.6 8.8L7.2 13.4Z"/>',
};

const GEAR_BODY =
    '<circle cx="8" cy="8" r="2.2"/><path d="M8 1.6V3.2M8 12.8V14.4M1.6 8H3.2M12.8 8H14.4M3.5 3.5L4.6 4.6M11.4 11.4L12.5 12.5M12.5 3.5L11.4 4.6M4.6 11.4L3.5 12.5"/>';

export function providerIconMarkup(id: ProviderId): string {
    return `${SVG_OPEN}${ICON_BODIES[id]}</svg>`;
}

export function gearIconMarkup(): string {
    return `${SVG_OPEN}${GEAR_BODY}</svg>`;
}
