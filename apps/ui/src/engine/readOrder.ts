// Which of several reads of one thing, begun one after another, may still say
// something: a reply is stale once a newer read has concluded, by answering or
// by failing. While a newer read is still out, an older answer is the best data so far.

export class ReadOrder {
  private started = 0;
  private concluded = 0;

  /** A read begins; returns its number. */
  begin(): number {
    this.started += 1;
    return this.started;
  }

  /** The read answered: true if no newer read has concluded, so its answer is the one to use. */
  answers(read: number): boolean {
    return this.conclude(read);
  }

  /** The read failed: true if no newer read has concluded, so its failure is the one to show. */
  fails(read: number): boolean {
    return this.conclude(read);
  }

  private conclude(read: number): boolean {
    if (read <= this.concluded) {
      return false;
    }
    this.concluded = read;
    return true;
  }
}
