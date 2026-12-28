import type {
  CaptureSettings,
  ListConnectedResult,
  ListRecentResult,
  SettingsView,
  SiteRuleChoice,
} from "../engine/rpc.gen";
import type { FakeSettings } from "./fakeSettings";

function captureOf(view: SettingsView): CaptureSettings {
  return {
    minSize: view["capture.min_size"],
    siteRules: view["capture.site_rules"],
    dialog: view["capture.dialog"],
  };
}

/** The preview engine's capture methods, over its settings. */
export class FakeCapture {
  constructor(private readonly read: () => FakeSettings) {}

  captureConnect = async (): Promise<null> => null;
  captureListConnected = async (): Promise<ListConnectedResult> => ({ connected: [] });
  captureListRecent = async (): Promise<ListRecentResult> => ({ jobs: [] });
  captureGetSettings = async (): Promise<CaptureSettings> => captureOf(this.read().get());
  captureSetSiteRule = async ({
    site,
    rule,
  }: {
    site: string;
    rule: SiteRuleChoice;
  }): Promise<CaptureSettings> => {
    const kept = this.read().get()["capture.site_rules"].filter((entry) => entry.site !== site);
    const next = rule === "default" ? kept : [...kept, { site, rule }];
    return captureOf(this.read().patch({ "capture.site_rules": next }));
  };
}