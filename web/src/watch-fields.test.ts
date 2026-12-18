import { describe, expect, it } from "vitest";

import {
  checked,
  focusOn,
  inputOf,
  MAX_TITLE,
  NO_SEARCH,
  problemsHeading,
  problemsOf,
  TITLE_FIELD,
  titleError,
  toField,
  urlError,
  urlFields,
} from "./watch-fields.ts";

const CELEBRITY = "https://www.celebritycruises.com/cruise-search?made-up=1";
const NORWEGIAN = "https://www.ncl.com/vacations?made-up=2";

describe("the form's checks", () => {
  it("words each fault of a name as the mock does", () => {
    expect(titleError("   ")).toBe("Give this watch a name.");
    expect(titleError("x".repeat(MAX_TITLE + 1))).toBe(
      "Use a shorter name. This one has 101 characters, and 100 is the most.",
    );
    expect(titleError("Jan\t2028")).toBe(
      "Use a name with no tab or other control character in it.",
    );
    expect(titleError("🚢".repeat(MAX_TITLE))).toBeNull();
  });

  it("tells an address from another site from one that is not a whole address", () => {
    expect(urlError("celebrity", ` ${CELEBRITY} `)).toBeNull();
    expect(urlError("norwegian", "")).toBeNull();
    expect(urlError("celebrity", NORWEGIAN)).toBe(
      "This address is not from Celebrity's site. Search there, then copy the whole address.",
    );
    expect(urlError("norwegian", "www.ncl.com/vacations")).toBe(
      "This is not a whole address. It should start with https.",
    );
    expect(urlError("norwegian", "http://www.ncl.com/vacations")).toBe(
      "This is not a whole address. It should start with https.",
    );
  });

  it("ties a watch with no search to the first line's field, and lists each fault once", () => {
    const fields = checked({ title: TITLE_FIELD, urls: urlFields() });
    expect(fields.urls.map((url) => url.error)).toStrictEqual([NO_SEARCH, null]);
    expect(fields.urls[0]?.describedBy).toBe("help-celebrity wrong-celebrity");
    expect(fields.urls[0]?.invalid).toBe(true);
    expect(fields.urls[1]?.describedBy).toBe("help-norwegian");
    expect(problemsOf([fields.title, ...fields.urls])).toStrictEqual([
      { field: "field-title", href: "#field-title", text: "Name: give this watch a name." },
      {
        field: "field-celebrity",
        href: "#field-celebrity",
        text: "Celebrity Cruises: paste the address of at least one search, in this box or the one below.",
      },
    ]);
  });

  it("counts the faults in the summary's heading", () => {
    expect([problemsHeading(0), problemsHeading(1), problemsHeading(2)]).toStrictEqual([
      "",
      "1 thing needs putting right",
      "2 things need putting right",
    ]);
  });

  it("sends only the lines filled in, trimmed", () => {
    const urls = urlFields({
      id: "2b3c4d5e-6f7a-4b8c-9d0e-1f2a3b4c5d6e",
      title: "A",
      searches: [{ cruiseLine: "norwegian", url: ` ${NORWEGIAN}\n` }],
    });
    expect(inputOf({ title: { ...TITLE_FIELD, value: " A " }, urls })).toStrictEqual({
      title: "A",
      searches: [{ cruiseLine: "norwegian", url: NORWEGIAN }],
    });
  });

  it("moves the focus to the element named, and does nothing without one", () => {
    const focused: string[] = [];
    const there = new Map([["there", { focus: () => focused.push("there") }]]);
    const find = (id: string) => there.get(id);
    expect(focusOn(null, find, 0)).toBe(0);
    expect(focusOn({ id: "missing", n: 1 }, find, 0)).toBe(1);
    expect(focusOn({ id: "there", n: 2 }, find, 1)).toBe(2);
    expect(focused).toStrictEqual(["there"]);
  });

  it("moves a focus once, so that typing after it keeps the focus in its field", () => {
    const focused: string[] = [];
    const find = (id: string) => ({
      focus: () => {
        focused.push(id);
      },
    });
    const focus = { id: "problems", n: 3 };
    const applied = focusOn(focus, find, 2);
    expect(focusOn(focus, find, applied)).toBe(3);
    expect(focusOn({ id: "older", n: 1 }, find, applied)).toBe(3);
    expect(focused).toStrictEqual(["problems"]);
  });

  it("brings a field into view, its label and error with it, then focuses its input", () => {
    const done: string[] = [];
    const input = {
      focus: (options: { readonly preventScroll: boolean }) => {
        done.push(`focus ${String(options.preventScroll)}`);
      },
      closest: (selector: string) => ({
        scrollIntoView: () => {
          done.push(`scroll ${selector}`);
        },
      }),
    };
    const inputs = new Map([["title", input]]);
    toField("title", (id) => inputs.get(id));
    toField("missing", (id) => inputs.get(id));
    expect(done).toStrictEqual(["focus true", "scroll .field"]);
  });
});
