import { PLUGINS_EMPTY_SCENARIOS } from "./pluginsEmpty.ts";
import { LOAD_BANNER_SCENARIOS } from "./loadBanners.ts";
import { ADD_NOTHING_SCENARIOS } from "./addNothing.ts";
import { ADD_REPEAT_SCENARIOS } from "./addRepeats.ts";
import { START_FAILED_SCENARIOS } from "./startFailed.ts";
import type { Scenario } from "../run/context.ts";
import { ADD_SCENARIOS } from "./add.ts";
import { CATEGORY_SCENARIOS } from "./categories.ts";
import { CATEGORY_EDIT_SCENARIOS } from "./categoryEdits.ts";
import { CATEGORY_WAIT_SCENARIOS } from "./categoryWaits.ts";
import { CATEGORY_REFUSAL_SCENARIOS } from "./categoryRefusals.ts";
import { CLI_SCENARIOS } from "./cli.ts";
import { DETAIL_SCENARIOS } from "./detailPane.ts";
import { QUEUE_SCENARIOS } from "./queues.ts";
import { REQUEST_SCENARIOS } from "./requestOptions.ts";
import { CRASH_REPORT_SCENARIOS } from "./crashReports.ts";
import { PROXY_SCENARIOS } from "./proxies.ts";
import { PROXY_FAILURE_SCENARIOS } from "./proxyFailures.ts";
import { LAUNCHER_START_SCENARIOS } from "./launcherStart.ts";
import { LIST_SCENARIOS } from "./list.ts";
import { LIST_COUNT_SCENARIOS } from "./listCounts.ts";
import { CONTROL_SCENARIOS } from "./control.ts";
import { HISTORY_SCENARIOS } from "./history.ts";
import { HISTORY_QUESTION_SCENARIOS } from "./historyQuestion.ts";
import { INTEGRITY_SCENARIOS } from "./integrity.ts";
import { FIRST_START_LINK_SCENARIOS } from "./firstStartLink.ts";
import { NOTIFICATION_CLICK_SCENARIOS } from "./notificationClick.ts";
import { OVER_CAP_SCENARIOS } from "./overCap.ts";
import { PALETTE_SCENARIOS } from "./palette.ts";
import { PALETTE_COMMAND_SCENARIOS } from "./paletteCommands.ts";
import { PALETTE_FIND_SCENARIOS } from "./paletteFind.ts";
import { REPEATED_RAISE_SCENARIOS } from "./repeatedRaise.ts";
import { TOKEN_SHAPE_SCENARIOS } from "./tokenShape.ts";
import { CHILD_ENVIRONMENT_SCENARIOS } from "./childEnvironment.ts";
import { LAUNCHER_FIRST_SCENARIOS } from "./launcherFirst.ts";
import { LAUNCHER_FOCUS_SCENARIOS } from "./launcherFocus.ts";
import { OPEN_BEHIND_SCENARIOS } from "./openWhileBehind.ts";
import { REMOVE_SCENARIOS } from "./remove.ts";
import { RETRY_SCENARIOS } from "./retry.ts";
import { SETTINGS_SCENARIOS } from "./settings.ts";
import { SETTINGS_RAISE_SCENARIOS } from "./settingsRaise.ts";
import { WELCOME_SCENARIOS } from "./welcome.ts";
import { WELCOME_AGAIN_SCENARIOS } from "./welcomeAgain.ts";
import { WELCOME_RULE_SCENARIOS } from "./welcomeRule.ts";
import { WELCOME_STEP_SCENARIOS } from "./welcomeSteps.ts";
import { WINDOW_RAISE_SCENARIOS } from "./windowRaise.ts";
import { LIMIT_SCENARIOS } from "./limits.ts";

/** The catalogue in qa/scenarios/, in run order; QA-WEL-01 first, as every other scenario assumes its first launch. */
export const SCENARIOS: readonly Scenario[] = [
  ...WELCOME_SCENARIOS,
  ...WELCOME_RULE_SCENARIOS,
  ...WELCOME_STEP_SCENARIOS,
  ...WELCOME_AGAIN_SCENARIOS,
  ...ADD_SCENARIOS,
  ...ADD_REPEAT_SCENARIOS,
  ...CONTROL_SCENARIOS,
  ...RETRY_SCENARIOS,
  ...INTEGRITY_SCENARIOS,
  ...REMOVE_SCENARIOS,
  ...CLI_SCENARIOS,
  ...DETAIL_SCENARIOS,
  ...QUEUE_SCENARIOS,
  ...REQUEST_SCENARIOS,
  ...CRASH_REPORT_SCENARIOS,
  ...PROXY_SCENARIOS,
  ...PROXY_FAILURE_SCENARIOS,
  ...LIST_SCENARIOS,
  ...LIST_COUNT_SCENARIOS,
  ...SETTINGS_SCENARIOS,
  ...SETTINGS_RAISE_SCENARIOS,
  ...WINDOW_RAISE_SCENARIOS,
  ...LAUNCHER_START_SCENARIOS,
  ...OPEN_BEHIND_SCENARIOS,
  ...LAUNCHER_FIRST_SCENARIOS,
  ...LAUNCHER_FOCUS_SCENARIOS,
  ...CHILD_ENVIRONMENT_SCENARIOS,
  ...PALETTE_SCENARIOS,
  ...PALETTE_COMMAND_SCENARIOS,
  ...PALETTE_FIND_SCENARIOS,
  ...REPEATED_RAISE_SCENARIOS,
  ...TOKEN_SHAPE_SCENARIOS,
  ...OVER_CAP_SCENARIOS,
  ...FIRST_START_LINK_SCENARIOS,
  ...NOTIFICATION_CLICK_SCENARIOS,
  ...HISTORY_SCENARIOS,
  ...HISTORY_QUESTION_SCENARIOS,
  ...CATEGORY_SCENARIOS,
  ...CATEGORY_REFUSAL_SCENARIOS,
  ...CATEGORY_EDIT_SCENARIOS,
  ...CATEGORY_WAIT_SCENARIOS,
  ...START_FAILED_SCENARIOS,
  ...ADD_NOTHING_SCENARIOS,
  ...PLUGINS_EMPTY_SCENARIOS,
  ...LOAD_BANNER_SCENARIOS,
  ...LIMIT_SCENARIOS,
];
