import { Progress } from "@kobalte/core/progress";

export interface ProgressBarProps {
  label: string;
  /** 0–100; omit for an indeterminate bar. */
  value?: number;
}

export function ProgressBar(props: ProgressBarProps) {
  return (
    <Progress class="bw-progress" value={props.value} indeterminate={props.value === undefined} aria-label={props.label}>
      <Progress.Track class="bw-progress-track">
        <Progress.Fill class="bw-progress-fill" />
      </Progress.Track>
    </Progress>
  );
}
