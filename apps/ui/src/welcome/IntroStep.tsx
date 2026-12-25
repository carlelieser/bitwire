import { message } from "../i18n";

export function IntroStep() {
  return <p class="welcome-lead">{message("welcome-intro-lead")}</p>;
}
