// Step 2: Settings → General's own folder and sorting rows.

import { labelOf } from "../settings/catalog";
import { EngineSwitchSetting, FolderSetting } from "../settings/EngineFields";
import type { StepProps } from "./step";

export function FolderStep(props: StepProps) {
  return (
    <>
      <FolderSetting
        engine={props.settings}
        label={labelOf("general", "folder")}
        chooseFolder={props.shell.chooseFolder}
        onProblem={(problem) => props.reportProblem("folder", problem)}
        onEmptied={() => props.unstage("storage.default_dir")}
        refusal={props.fieldRefusal()?.text}
        onEdit={props.clearFieldRefusal}
      />
      <EngineSwitchSetting engine={props.settings} setting="storage.sort_by_category" label={labelOf("general", "sortByCategory")} />
    </>
  );
}
