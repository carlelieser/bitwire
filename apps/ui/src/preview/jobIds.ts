// Job ids in the fake engine: the engine's own, ULIDs that sort by code
// point, and the fake's, `j` and a number, which stand for them and sort
// by that number, so a list by id is the order the fake added its jobs.

const FAKE_ID = /^j(\d+)$/;
/** 26 letters of Crockford's base32, in any case, as the engine reads a ULID. */
const ULID = /^[0-9A-HJKMNP-TV-Z]{26}$/i;

/** Whether `text` is a job id the engine, or the fake, would read. */
export function isJobId(text: string): boolean {
  return ULID.test(text) || FAKE_ID.test(text);
}

function fakeNumber(id: string): number | undefined {
  const number = FAKE_ID.exec(id)?.[1];
  return number === undefined ? undefined : Number(number);
}

/** Ids in the engine's order: oldest first. */
export function compareIds(left: string, right: string): number {
  const leftNumber = fakeNumber(left);
  const rightNumber = fakeNumber(right);
  if (leftNumber !== undefined && rightNumber !== undefined) {
    return leftNumber - rightNumber;
  }
  if (left === right) {
    return 0;
  }
  return left < right ? -1 : 1;
}
