import { describe, expect, it } from "vitest";

import { columnChoice, columnMenuGroups } from "./columnChoices";
import { defaultLayout, toggleColumn } from "./columns";

describe("columnMenuGroups", () => {
  it("lists every column as a switch, then Reset columns", () => {
    const groups = columnMenuGroups(defaultLayout());

    expect(groups[0]?.map((item) => item.label)).toEqual(["Name", "Size", "Progress", "Speed", "ETA", "State", "Added", "Connections", "Checksum"]);
    expect(groups[1]?.map((item) => item.label)).toEqual(["Reset columns"]);
    expect(groups[1]?.[0]?.isChecked).toBeUndefined();
  });

  it("checks the shown columns and leaves Connections and Checksum unchecked by default", () => {
    const checked = columnMenuGroups(defaultLayout())[0]?.map((item) => [item.label, item.isChecked]);

    expect(checked).toEqual([["Name", true], ["Size", true], ["Progress", true], ["Speed", true], ["ETA", true], ["State", true], ["Added", true], ["Connections", false], ["Checksum", false]]);
  });

  it("follows the layout as columns are turned on and off", () => {
    const layout = toggleColumn(toggleColumn(defaultLayout(), "connections"), "eta");
    const checked = Object.fromEntries((columnMenuGroups(layout)[0] ?? []).map((item) => [item.id, item.isChecked]));

    expect(checked).toMatchObject({ connections: true, eta: false });
  });

  it("disables Name, which cannot be hidden", () => {
    const disabled = columnMenuGroups(defaultLayout())[0]?.filter((item) => item.isDisabled).map((item) => item.id);

    expect(disabled).toEqual(["name"]);
  });
});

describe("columnChoice", () => {
  it("reads a column item as a toggle and Reset columns as a reset", () => {
    expect(columnChoice("speed")).toEqual({ type: "toggle", key: "speed" });
    expect(columnChoice("reset")).toEqual({ type: "reset" });
  });
});
