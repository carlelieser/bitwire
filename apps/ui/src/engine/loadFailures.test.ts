import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { createLoadFailures } from "./loadFailures";

const open = () => createRoot(() => createLoadFailures());

describe("the load failures", () => {
  it("show nothing until a read fails", () => {
    expect(open().message()).toBeNull();
  });

  it("say what failed and why, in the words of each thing", () => {
    const failures = open();
    failures.report("queues").failed(new Error("queues gone"));
    expect(failures.message()).toBe("Bitwire couldn't load your queues: queues gone");

    failures.report("history").failed(new Error("no status"));
    failures.report("queues").recovered();
    expect(failures.message()).toBe("Bitwire couldn't load your download history: no status");
  });

  it("end the counts' reason with a full stop, once", () => {
    const failures = open();
    failures.report("counts").failed(new Error("not ready."));

    expect(failures.message()).toBe("Bitwire couldn't load your download counts: not ready.");
  });

  it("go when a read of the same thing answers, and not when a read of another does", () => {
    const failures = open();
    failures.report("categories").failed(new Error("gone"));
    failures.report("queues").recovered();
    expect(failures.message()).not.toBeNull();

    failures.report("categories").recovered();
    expect(failures.message()).toBeNull();
  });

  it("show the first of several failures in a fixed order, and the next when it goes", () => {
    const failures = open();
    failures.report("counts").failed(new Error("c"));
    failures.report("categories").failed(new Error("k"));
    failures.report("downloads").failed(new Error("d"));
    expect(failures.message()).toBe("Bitwire couldn't load your downloads: d");

    failures.report("downloads").recovered();
    expect(failures.message()).toBe("Bitwire couldn't load your categories: k");
  });
});
