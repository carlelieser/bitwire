// The main window's shape, with nothing in it, while the engine has not said
// whether the welcome flow shows.

export function WindowSkeleton() {
  return (
    <div class="window" aria-busy={true}>
      <aside class="sidebar" />
      <main class="content">
        <div class="job-list" />
      </main>
      <footer class="status-bar">
        <span>Connecting…</span>
      </footer>
    </div>
  );
}
