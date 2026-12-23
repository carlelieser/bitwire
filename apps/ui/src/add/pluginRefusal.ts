// The engine's refusals of the add dialog's plugin values (PLUGINS §7.5 "The
// add dialog", "Refusals shown"): a refused value shows under its field until
// edited; a refusal of a whole set shows atop its section and probes and
// plans the row again, after which the section is drawn from the new answers.

import { createSignal } from "solid-js";

import { pluginValueRefusal } from "../plugins/addPath";
import { type FormState, refused } from "../plugins/form";
import type { ProbeResult } from "../engine/rpc.gen";
import type { Entry } from "./model";
import type { SectionView, SharedView } from "./pluginForms";
import { batchOf } from "./pluginRows";
import { AddFailure } from "./submit";

interface Whole {
  message: string;
  probe: ProbeResult | undefined;
  version: number;
}

export interface RefusalsDeps {
  plan: { version: () => number; replan: () => void };
  reprobe: (input: string) => void;
}

/** What a refusal is put on: the sections of the rows and calls the dialog sent. */
export interface RefusalPlaces {
  ownViews: (entry: Entry) => SectionView[];
  sharedViews: () => SharedView[];
  put: (target: string, form: FormState) => void;
}

type Found = NonNullable<ReturnType<typeof pluginValueRefusal>>;

const isFor = (found: Found) => (view: SectionView) => found.key === undefined || view.section.extension === found.key;

function placeOf(found: Found, failed: readonly Entry[], places: RefusalPlaces): { view: SectionView; row?: Entry } | undefined {
  if (found.entry === undefined) {
    const batch = failed[0] === undefined ? undefined : batchOf(failed[0]);
    const view = places.sharedViews().find((each) => each.batch === batch && isFor(found)(each));
    return view === undefined ? undefined : { view };
  }
  const row = failed[found.entry];
  const kind = found.field === "answers" ? "answers" : "steps";
  const view = row === undefined ? undefined : places.ownViews(row).find((each) => each.section.kind === kind && isFor(found)(each));
  return view === undefined || row === undefined ? undefined : { view, row };
}

export function createRefusals(deps: RefusalsDeps) {
  const [wholes, setWholes] = createSignal<ReadonlyMap<string, Whole>>(new Map());
  const wholeFor = (target: string, probe: ProbeResult | undefined): string | undefined => {
    const whole = wholes().get(target);
    const isSameRow = probe === undefined || probe === whole?.probe;
    return whole !== undefined && whole.version === deps.plan.version() && isSameRow ? whole.message : undefined;
  };
  const refuseWhole = (found: Found, view: SectionView, row: Entry | undefined) => {
    const probe = row?.status.kind === "ready" ? row.status.probe : undefined;
    setWholes((all) => new Map([...all, [view.target, { message: found.message, probe, version: deps.plan.version() }]]));
    if (row !== undefined) {
      deps.reprobe(row.input);
    }
    deps.plan.replan();
  };
  /** Puts a refusal of plugin values where it belongs; false for any other refusal, or one of a section no longer drawn. */
  const refuse = (error: unknown, places: RefusalPlaces): boolean => {
    const failed = error instanceof AddFailure ? error.failed : [];
    const found = pluginValueRefusal(error instanceof AddFailure ? error.cause : error);
    const place = found === undefined ? undefined : placeOf(found, failed, places);
    if (found === undefined || place === undefined) {
      return false;
    }
    const fieldId = found.fieldId;
    if (fieldId !== undefined && place.view.section.fields.some((field) => field.id === fieldId)) {
      places.put(place.view.target, refused(place.view.view.form, new Map([[fieldId, found.message]])));
    } else {
      refuseWhole(found, place.view, place.row);
    }
    return true;
  };
  return { wholeFor, refuse };
}
