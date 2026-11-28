import { expect, it } from "vitest";
import { serializeCsv } from "./presentation.js";

it("keeps contract output inert when CSV is opened in a spreadsheet", () => {
  const csv = serializeCsv([
    ["row", "result"],
    [1, '=HYPERLINK("https://example.invalid","click")'],
    [2, " \t+SUM(1,2)"],
    [3, "@SUM(1,2)"],
    [4, "-1+2"],
    [5, "\r=1+1"],
  ]);
  expect(csv).toBe('"row","result"\n"1","\'=HYPERLINK(""https://example.invalid"",""click"")"\n"2","\' \t+SUM(1,2)"\n"3","\'@SUM(1,2)"\n"4","\'-1+2"\n"5","\'\r=1+1"');
});

it("preserves exact large quantities, embedded quotes and line breaks", () => {
  expect(serializeCsv([["9007199254740993", 'a,"b"\nc', null, "0x1234"]]))
    .toBe('"9007199254740993","a,""b""\nc","","0x1234"');
});
