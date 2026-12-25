// The main window's shape, with nothing in it, while the engine has not said
// whether the welcome flow shows. The connection says what it does as in the
// window (FEATURES F-5.1 "Engine connection").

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
