// QA-QUE-01's checks, each with the documentation it is judged by (FEATURES §F-3.1 and §5 Sidebar, Queues).

import type { CheckSpec } from "../run/recorder.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]): CheckSpec => ({ id, docRefs, expected, severityIfFail });
const SIDEBAR = "FEATURES §5 Sidebar, 3 Queues";
const F31 = "FEATURES §F-3.1";

export const QUE = {
  fresh: spec("1.1", [`${SIDEBAR}: "**+** beside the heading creates a queue"`, `${SIDEBAR}, Sheet: "Titled \\"New queue\\"… **Downloads at once** (stepper 1–32…; 3 for a new queue, as the Default queue starts with)… **Speed limit** (… off for a new queue, which reads \\"No limit\\"…)"`], "+ opens a sheet titled \"New queue\" with Downloads at once 3 and Speed limit reading \"No limit\"", "S3"),
  refused: spec("1.2", [`${SIDEBAR}, Sheet: "**Name** (spaces at either end trimmed; 1–64 characters, unlike any other queue's name ignoring case: \\"Enter a name.\\" (also for only spaces)… \\"A queue named {name} already exists.\\")… **Save** is disabled while a field is invalid"`, "P-127 (Product): {name} is the existing queue's name as the sidebar shows it, \"A queue named Default already exists.\""], "a name of spaces reads \"Enter a name.\" and \"default\" reads \"A queue named Default already exists.\", each with Save disabled", "S4"),
  created: spec("1.3", [`${SIDEBAR}: "Default queue, then user queues in user order"`, `${SIDEBAR}, Sheet: "\`Enter\` in a field saves"`, `${F31}: "Named queues with max concurrent jobs"`], "\"  Two  \" with 2 at once, saved with Enter: the sheet closes, the sidebar lists Default then Two, and the engine holds a queue Two (name trimmed) running 2 at once", "S2"),
  focusPlus: spec("1.4", [`${SIDEBAR}, Focus: "After the sheet or the delete question closes, focus returns to the queue (to **+** after a new queue…)"`], "after the save, the focus is on + (New queue)", "S4"),
  edited: spec("2.1", [`${SIDEBAR}: "a queue's context menu has **Edit…** (sheet: name, concurrency, speed limit, folder)"`, `${SIDEBAR}, Sheet: "Titled \\"New queue\\" or \\"Edit queue\\""`], "Default's menu Edit… opens \"Edit queue\" holding Default and 3; saved with 2, the engine's Default queue runs 2 at once", "S2"),
  atMost: spec("2.2", [`${F31}, Accept: "a queue with concurrency 2 and 5 jobs never has more than 2 \`Active\`; jobs start in list order."`], "with 5 downloads added to Default: never more than 2 active over 15 s, and the 2 active are the first two in the list", "S2"),
  inOrder: spec("2.3", [`${F31}, Accept: "jobs start in list order"`], "the person pauses the first (Space): the third in the list starts, the fourth and fifth stay waiting", "S2"),
  paused: spec("3.1", [`${F31}: "Pausing a queue pauses its running and waiting downloads and starts none, new ones included, until it is resumed"`, `${SIDEBAR}, Menu: "**Pause** or **Resume**, whichever applies"`], "Default's menu Pause: every unfinished download in it is paused within 5 s and none starts in the next 5 s; its menu then offers Resume and not Pause", "S2"),
  pausedLook: spec("3.2", [`${SIDEBAR}, Menu: "A paused queue shows the paused icon, with \\"Paused\\" as its count's tooltip. This is not built yet"`], "a paused icon on the paused queue", "S4"),
  resumed: spec("3.3", [`${F31}: "resuming it resumes those its pause paused and leaves the ones the person paused on their own"`], "Default's menu Resume: the downloads its pause paused run or wait again; the one the person paused stays paused", "S2"),
  moved: spec("4.1", ['FEATURES §5 Context menu: "Move to queue ▸… moves only the jobs not already in the queue to its end"'], "the fifth download's menu Move to queue ▸ Two: the engine puts it in Two", "S3"),
  asked: spec("4.2", ['FEATURES §5 Messages, confirmations: "Delete queue | \\"Delete the queue {name}?\\" | \\"Its {n} downloads move to the {default} queue.\\"; one: \\"Its 1 download moves to the {default} queue.\\"… | **Keep** / **Delete queue**"'], "Two's menu Delete…: \"Delete the queue Two?\", \"Its 1 download moves to the Default queue.\", buttons Keep and Delete queue", "S3"),
  deleted: spec("4.3", [`${F31}: "Removing a queue moves its jobs to the default queue."`, `${SIDEBAR}: "The Default queue cannot be deleted."`], "Delete queue: Two leaves the sidebar and the engine, its download is in the Default queue, and Default's menu has no Delete…", "S2"),
  focusDefault: spec("4.4", [`${SIDEBAR}, Focus: "(… to the Default queue after a delete)"`], "after the delete, the focus is on the Default queue", "S4"),
};
