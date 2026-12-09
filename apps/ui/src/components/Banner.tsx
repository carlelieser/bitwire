import type { JSX } from "solid-js";

export interface BannerProps {
  severity: "info" | "warning" | "danger";
  children: JSX.Element;
  actions?: JSX.Element;
}

/** A full-width message above the job list; announced politely. */
export function Banner(props: BannerProps) {
  return (
    <div class="bw-banner" data-severity={props.severity} role="status">
      <div class="bw-banner-message">{props.children}</div>
      {props.actions}
    </div>
  );
}
