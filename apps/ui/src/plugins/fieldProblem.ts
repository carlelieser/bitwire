// What is wrong with a plugin field's value, as the client's own checks
// find it (PLUGINS §7.5); `problemText` gives each its words.

export type FieldProblem =
  | { kind: "required" }
  | { kind: "wrongType" }
  | { kind: "pattern" }
  | { kind: "tooShort"; min: number }
  | { kind: "tooLong"; max: number }
  | { kind: "notANumber" }
  | { kind: "belowMin"; min: number }
  | { kind: "aboveMax"; max: number }
  | { kind: "notAStep"; step: number }
  | { kind: "notAChoice" }
  | { kind: "tooMany"; max: number }
  | { kind: "itemPattern"; index: number }
  | { kind: "keyPattern"; index: number }
  | { kind: "duplicateKey"; index: number }
  | { kind: "itemTooLong"; index: number; max: number }
  | { kind: "keyTooLong"; index: number; max: number }
  | { kind: "valueTooLong"; index: number; max: number }
  | { kind: "tooMuchWork"; steps: number }
  | { kind: "notAUrl" }
  | { kind: "scheme"; schemes: string[] }
  | { kind: "userInfo" }
  | { kind: "portRequired" }
  | { kind: "portZero" };
