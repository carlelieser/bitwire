// The jobs a notification asked the main window to show, which the shell
// holds until the window takes them: a notification activated before the
// window has a job list, as when it starts Bitwire, is shown once it has one.

interface Source {
  listen(listener: () => void): () => void;
  take(): Promise<string[]>;
}

export function followShownJobs(source: Source, show: (ids: string[]) => void): () => void {
  const take = () => void source.take().then((ids) => ids.length > 0 && show(ids));
  const stop = source.listen(take);
  take();
  return stop;
}
