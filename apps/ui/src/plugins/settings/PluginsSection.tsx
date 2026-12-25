// Settings → Plugins: the list, or one plugin's page. A page whose plugin
// was uninstalled goes back to the list.

import { createMemo, createSignal, Show } from "solid-js";

import { toasts } from "../../components";
import type { Words } from "../../i18n";
import { usePlugins } from "../context";
import type { FolderPicker, Picked } from "../../shell";
import { createToggle, PluginList } from "./PluginList";
import { PluginPage } from "./PluginPage";

export interface PluginsSectionProps {
  choosePackage: () => Promise<Picked | null>;
  chooseFolder?: FolderPicker;
}

const toast = (message: Words) => void toasts.show({ message });

export function PluginsSection(props: PluginsSectionProps) {
  const plugins = usePlugins();
  const [openId, setOpenId] = createSignal<string>();
  return (
    <Show when={plugins}>
      {(found) => {
        const toggle = createToggle(found(), toast);
        const opened = createMemo(() => found().entries().find((entry) => entry.plugin.id === openId()));
        return (
          <Show when={opened()} fallback={<PluginList plugins={found()} choosePackage={props.choosePackage} onOpen={setOpenId} toggle={toggle} />}>
            {(entry) => <PluginPage plugins={found()} entry={entry()} toggle={toggle} toast={toast} onBack={() => setOpenId(undefined)} {...(props.chooseFolder === undefined ? {} : { chooseFolder: props.chooseFolder })} />}
          </Show>
        );
      }}
    </Show>
  );
}
