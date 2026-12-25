// A reply is stale once a newer read has concluded; while a newer read is still out, an older answer is the best data so far.

export class ReadOrder {
  private started = 0;
  private concluded = 0;

  begin(): number {
    this.started += 1;
    return this.started;
  }

  answers(read: number): boolean {
    return this.conclude(read);
  }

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
