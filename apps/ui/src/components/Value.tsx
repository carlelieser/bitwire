import "./value.css";

export interface ValueProps {
  /** A host or link reads left to right; other text takes its direction from itself. */
  kind?: "text" | "link";
  children: string;
}

export function Value(props: ValueProps) {
  return (
    <span class="bw-value" dir={props.kind === "link" ? "ltr" : "auto"}>
      {props.children}
    </span>
  );
}
