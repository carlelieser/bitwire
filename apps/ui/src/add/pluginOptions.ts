// The option sources of the add dialog's plugin sections (PLUGINS §7.5 "The
// add dialog", "Option sources"): asked only for the sections drawn, the row
// shown and the shared ones, each with its surface and, for a row's own, the
// row as its extension is given it anyway.

import { createEffect, createSignal, onCleanup } from "solid-js";

import type { Plugins } from "../plugins/context";
import { type FormState, pluginValues, shownFields } from "../plugins/form";
import { OptionsLoader, type OptionsState } from "../plugins/options";
import type { OptionRow, OptionSurface } from "../plugins/wire";
import type { Section } from "../plugins/addFields";

/** A drawn section as its sources are asked for it. */
export interface Asked {
  target: string;
  section: Section;
  form: FormState;
  row?: OptionRow;
}

const surfaceOf = (section: Section): OptionSurface => (section.kind === "answers" ? `addDialog/${section.name}` : `stepOptions/${section.name}`);

const sourceIds = (form: FormState) => shownFields(form).flatMap((field) => ("options" in field && field.options.kind === "source" ? [field.id] : []));

const NO_STATES: ReadonlyMap<string, OptionsState> = new Map();

export function createSectionOptions(plugins: Plugins, drawn: () => readonly Asked[]) {
  const [states, setStates] = createSignal<ReadonlyMap<string, ReadonlyMap<string, OptionsState>>>(new Map());
  /** Each drawn section's loader, made again when its row's facts change. */
  const loaders = new Map<string, { loader: OptionsLoader; row: string }>();
  const onChange = (target: string) => (fieldId: string, state: OptionsState) => setStates((all) => new Map([...all, [target, new Map([...(all.get(target) ?? []), [fieldId, state]])]]));
  const loaderOf = (each: Asked) => {
    const row = JSON.stringify(each.row ?? null);
    const found = loaders.get(each.target);
    if (found !== undefined && found.row === row) {
      return found.loader;
    }
    found?.loader.stop();
    const loader = new OptionsLoader({ gateway: plugins.gateway, scheduler: plugins.scheduler, pluginId: each.section.pluginId, surface: surfaceOf(each.section), ...(each.row === undefined ? {} : { row: each.row }), onChange: onChange(each.target) });
    loaders.set(each.target, { loader, row });
    return loader;
  };
  createEffect(() => {
    const shown = drawn();
    for (const [target, { loader }] of loaders) {
      if (!shown.some((each) => each.target === target)) {
        loader.stop();
        loaders.delete(target);
      }
    }
    for (const each of shown) {
      const sources = sourceIds(each.form);
      if (sources.length > 0 || loaders.has(each.target)) {
        loaderOf(each).show(sources, pluginValues(each.form));
      }
    }
  });
  onCleanup(() => loaders.forEach(({ loader }) => loader.stop()));
  return {
    of: (target: string): ReadonlyMap<string, OptionsState> => states().get(target) ?? NO_STATES,
    retry: (target: string, fieldId: string) => loaders.get(target)?.loader.retry(fieldId),
  };
}
