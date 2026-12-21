// The jobs a notification asked the main window to show, which the shell
// holds until the window takes them: a notification activated before the
// window has a job list, as when it starts Bitwire, is shown once it has one.

interface Source {
  /** The shell tells that jobs wait. */
  listen(listener: () => void): () => void;
  /** The jobs waiting; none wait afterwards. */
  take(): Promise<string[]>;
}

/** Calls `show` with each set of jobs that waits, including any that waited for this window to start. */
export function followShownJobs(source: Source, show: (ids: string[]) => void): () => void {
  const take = () => void source.take().then((ids) => ids.length > 0 && show(ids));
  const stop = source.listen(take);
  take();
  return stop;
}
