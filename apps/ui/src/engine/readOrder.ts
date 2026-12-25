// Which of several reads of one thing, begun one after another, may still say
// something: an answer older than one already used, and a failure older than
// an answer, are stale.

export class ReadOrder {
  private started = 0;
  private answered = 0;

  /** A read begins; returns its number. */
  begin(): number {
    this.started += 1;
    return this.started;
  }

  /** The read answered: true if nothing newer has answered, so its answer is the one to use. */
  answers(read: number): boolean {
    if (read <= this.answered) {
      return false;
    }
    this.answered = read;
    return true;
  }

  /** The read failed: true if no newer read has answered. */
  fails(read: number): boolean {
    return read > this.answered;
  }
}
