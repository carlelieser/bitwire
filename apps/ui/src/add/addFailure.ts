import { fullSentence } from "../engine/dataFolder";
import { engineData, reasonOf } from "../engine/errors";
import type { FailureDetail } from "../engine/rpc.gen";
import { type Words, message } from "../i18n";
import { folderWords } from "../settings/folderRefusal";

const DETAILS: Readonly<Partial<Record<FailureDetail, string>>> = {
  credentials_unavailable: "add-credentials-unavailable",
  credentials_unreadable: "add-credentials-unreadable",
};

export function addFailure(error: unknown): Words {
  const data = engineData(error);
  if (data?.field === "conflict") {
    return message("add-overwrite-needs-name");
  }
  const detail = data?.error?.detail;
  const full = fullSentence("add-data-folder-full", error);
  const detailId = detail === undefined ? undefined : DETAILS[detail];
  return full ?? (detailId === undefined ? undefined : message(detailId)) ?? folderWords(error) ?? reasonOf(error);
}
