import type { AppSnapshot_Serialize, ProviderId } from "../bindings";

export interface FlyoutState {
    current: AppSnapshot_Serialize | null;
    settingsOpen: boolean;
    scanning: boolean;
    savingSetting: boolean;
    errorBanner: string | null;
    checkingUpdates: boolean;
    installingUpdate: boolean;
    updateCheckNote: string | null;
    lastBlurredAt: number;
    previousAttention: Map<ProviderId, string>;
    liveAnnouncement: string;
}

export const flyoutState: FlyoutState = {
    current: null,
    settingsOpen: false,
    scanning: false,
    savingSetting: false,
    errorBanner: null,
    checkingUpdates: false,
    installingUpdate: false,
    updateCheckNote: null,
    lastBlurredAt: 0,
    previousAttention: new Map(),
    liveAnnouncement: "",
};
