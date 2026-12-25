// Shown while the engine has not said whether the welcome flow shows.

import type { Connection } from "../engine/connection";
import { ConnectionBanner } from "../engine/ConnectionBanner";
import { StatusText } from "../engine/StatusText";

export function WindowSkeleton(props: { connection: Connection; onRestart: () => void }) {
  let content: HTMLElement | undefined;
  return (
    <div class="window" aria-busy={true}>
      <aside class="sidebar" />
      <main class="content" tabindex="-1" ref={content}>
        <ConnectionBanner connection={props.connection} onRestart={props.onRestart} mainRegion={() => content} />
        <div class="job-list" />
      </main>
      <footer class="status-bar">
        <StatusText connection={props.connection} />
      </footer>
    </div>
  );
}
