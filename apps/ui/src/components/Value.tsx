import "./value.css";

export interface ValueProps {
  /** A name, path, or reason takes its direction from its own text; a host or link reads left to right. */
  kind?: "text" | "link";
  children: string;
}

/** A value shown as its own element, set apart as its own direction run (P-80 point 4). */
export function Value(props: ValueProps) {
  return (
    <span class="bw-value" dir={props.kind === "link" ? "ltr" : "auto"}>
      {props.children}
    </span>
  );
}
