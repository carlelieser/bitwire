// Which engine methods each part of the Plugins interface needs (A-103). A
// part whose methods the engine does not all serve is not rendered.

export type PluginPart = "list" | "toggle" | "install" | "uninstall" | "permissions" | "activity" | "description" | "settingsTab" | "update" | "run";

export const PART_METHODS: Readonly<Record<PluginPart, readonly string[]>> = {
  list: ["plugin.list"],
  toggle: ["plugin.enable", "plugin.disable"],
  install: ["plugin.inspect", "plugin.install"],
  uninstall: ["plugin.uninstall"],
  permissions: ["plugin.grant", "plugin.revoke"],
  activity: ["plugin.logs"],
  description: ["plugin.ui", "plugin.getSettings", "plugin.invoke"],
  settingsTab: ["plugin.ui", "plugin.getSettings", "plugin.setSettings", "plugin.options", "plugin.invoke"],
  update: ["plugin.update"],
  run: ["plugin.run"],
};

const PARTS = Object.keys(PART_METHODS) as PluginPart[];

/** Whether every method `part` needs is in `served`. */
export function isServed(served: ReadonlySet<string>, part: PluginPart): boolean {
  return PART_METHODS[part].every((method) => served.has(method));
}

/** The parts that call `method`. */
export function partsUsing(method: string): PluginPart[] {
  return PARTS.filter((part) => PART_METHODS[part].includes(method));
}
