// What differs between two versions of a sailing, as Was and Now (E0.12-T03-S03, the mock).
import { describe, expect, it } from "vitest";

import { differences, isNews, nameOf, plusDays, timesOf, weekdayOf } from "./sailing-changes.ts";
import type { SailingRecord, Stop } from "./sailing-history.ts";

const port = (name: string, arrival: string | null, departure: string | null): Stop => ({
  kind: "port",
  name,
  arrival,
  departure,
});
const SEA: Stop = { kind: "at_sea" };

/** A made-up record of three days, its middle day's stops `middle`. */
function record(middle: readonly Stop[], title = "7 Night Caribbean"): SailingRecord {
  return {
    cruiseLine: "celebrity",
    ship: "Celebrity Aurora",
    departure: "2028-01-14",
    itinerary: { code: "AU07C114", title },
    days: [
      { date: "2028-01-14", stops: [port("Miami, Florida", null, "16:00")] },
      { date: "2028-01-15", stops: middle },
      { date: "2028-01-16", stops: [port("Miami, Florida", "07:00", null)] },
    ],
  };
}

describe("a stop's name and times", () => {
  it.each<[Stop, string]>([
    [SEA, "At sea"],
    [port("Cozumel, Mexico", "08:00", "17:00"), "Cozumel, Mexico"],
    [
      { kind: "scenic_cruising", name: "Gatun Lake", start: "06:30", end: "11:00" },
      "Gatun Lake (scenic cruising)",
    ],
  ])("names %j as %j", (stop, name) => {
    expect(nameOf(stop)).toBe(name);
  });

  it("gives a port's times as Arrives and Departs, leaving out a time it does not hold", () => {
    expect(timesOf(port("Cozumel", "08:00", "17:00"))).toStrictEqual([
      { verb: "Arrives", time: "8:00am", out: false },
      { verb: "Departs", time: "5:00pm", out: true },
    ]);
    expect(timesOf(port("Miami", null, "16:30"))).toStrictEqual([
      { verb: "Departs", time: "4:30pm", out: true },
    ]);
    expect(timesOf(port("Roatán", null, null))).toStrictEqual([]);
  });

  it("gives a scenic cruising's times as Starts and Ends, and a day at sea none", () => {
    expect(
      timesOf({ kind: "scenic_cruising", name: "Gatun Lake", start: "06:30", end: "11:00" }),
    ).toStrictEqual([
      { verb: "Starts", time: "6:30am", out: false },
      { verb: "Ends", time: "11:00am", out: true },
    ]);
    expect(timesOf(SEA)).toStrictEqual([]);
  });
});

describe("differences", () => {
  it("finds nothing between two records that are the same", () => {
    const same = record([port("Cozumel", "08:00", "17:00")]);
    expect(differences(same, same)).toStrictEqual([]);
  });

  it("says a different port, with Was and Now each whole", () => {
    expect(
      differences(
        record([port("Cozumel, Mexico", "08:00", "17:00")]),
        record([port("George Town, Grand Cayman", "08:00", "16:00")]),
      ),
    ).toStrictEqual([
      {
        head: "A different port",
        date: "2028-01-15",
        was: [
          {
            name: "Cozumel, Mexico",
            times: [
              { verb: "Arrives", time: "8:00am", out: false },
              { verb: "Departs", time: "5:00pm", out: true },
            ],
          },
        ],
        now: [
          {
            name: "George Town, Grand Cayman",
            times: [
              { verb: "Arrives", time: "8:00am", out: false },
              { verb: "Departs", time: "4:00pm", out: true },
            ],
          },
        ],
      },
    ]);
  });

  it("says a different time with only the times that moved", () => {
    expect(
      differences(
        record([port("Puerto Limón", "08:00", "17:00")]),
        record([port("Puerto Limón", "08:00", "18:00")]),
      ),
    ).toStrictEqual([
      {
        head: "A different time",
        date: "2028-01-15",
        was: [{ name: "Puerto Limón", times: [{ verb: "Departs", time: "5:00pm", out: true }] }],
        now: [{ name: "Puerto Limón", times: [{ verb: "Departs", time: "6:00pm", out: true }] }],
      },
    ]);
  });

  it("says times taken out, the Now with none", () => {
    expect(
      differences(record([port("Roatán", "08:00", "17:00")]), record([port("Roatán", null, null)])),
    ).toStrictEqual([
      {
        head: "Times taken out",
        date: "2028-01-15",
        was: [
          {
            name: "Roatán",
            times: [
              { verb: "Arrives", time: "8:00am", out: false },
              { verb: "Departs", time: "5:00pm", out: true },
            ],
          },
        ],
        now: [{ name: "Roatán", times: [] }],
      },
    ]);
  });

  it("shows the time that is left when a port loses its arrival (D265)", () => {
    const [change] = differences(
      record([port("Roatán", "08:00", "17:00")]),
      record([port("Roatán", null, "17:00")]),
    );
    expect(change).toStrictEqual({
      head: "A different time",
      date: "2028-01-15",
      was: [{ name: "Roatán", times: [{ verb: "Arrives", time: "8:00am", out: false }] }],
      now: [{ name: "Roatán", times: [{ verb: "Departs", time: "5:00pm", out: true }] }],
    });
  });

  it("shows the time that is left when a port loses its departure (D265)", () => {
    const [change] = differences(
      record([port("Roatán", "08:00", "17:00")]),
      record([port("Roatán", "08:00", null)]),
    );
    expect(change?.now).toStrictEqual([
      { name: "Roatán", times: [{ verb: "Arrives", time: "8:00am", out: false }] },
    ]);
    expect(change?.was).toStrictEqual([
      { name: "Roatán", times: [{ verb: "Departs", time: "5:00pm", out: true }] },
    ]);
  });

  it("gives no times, only when a port loses both (D265)", () => {
    const [change] = differences(
      record([port("Roatán", "08:00", "17:00")]),
      record([port("Roatán", null, null)]),
    );
    expect(change?.head).toBe("Times taken out");
    expect(change?.now).toStrictEqual([{ name: "Roatán", times: [] }]);
  });

  it("shows the time that is left when a scenic cruising loses its end", () => {
    const [change] = differences(
      record([{ kind: "scenic_cruising", name: "Gatun Lake", start: "06:30", end: "11:00" }]),
      record([{ kind: "scenic_cruising", name: "Gatun Lake", start: "06:30", end: null }]),
    );
    expect(change?.now).toStrictEqual([
      {
        name: "Gatun Lake (scenic cruising)",
        times: [{ verb: "Starts", time: "6:30am", out: false }],
      },
    ]);
  });

  it("shows the times there were when a port gains one, on the Was side", () => {
    const [change] = differences(
      record([port("Roatán", null, "17:00")]),
      record([port("Roatán", "08:00", "17:00")]),
    );
    expect(change?.was).toStrictEqual([
      { name: "Roatán", times: [{ verb: "Departs", time: "5:00pm", out: true }] },
    ]);
    expect(change?.now).toStrictEqual([
      { name: "Roatán", times: [{ verb: "Arrives", time: "8:00am", out: false }] },
    ]);
  });

  it.each<[readonly Stop[], readonly Stop[], string]>([
    [[port("Cozumel", "08:00", "17:00")], [SEA], "A day at sea instead of a port"],
    [[SEA], [port("Cozumel", "08:00", "17:00")], "A port instead of a day at sea"],
    [
      [port("Cozumel", "08:00", "17:00")],
      [port("Cozumel", "08:00", "17:00"), port("Roatán", "18:00", "22:00")],
      "A stop added",
    ],
    [
      [port("Cozumel", "08:00", "17:00"), port("Roatán", "18:00", "22:00")],
      [port("Cozumel", "08:00", "17:00")],
      "A stop taken out",
    ],
  ])("says %j to %j as %j", (before, after, head) => {
    expect(differences(record(before), record(after)).map((change) => change.head)).toStrictEqual([
      head,
    ]);
  });

  it("says a day at sea as a place with no times", () => {
    const [change] = differences(record([port("Cozumel", "08:00", "17:00")]), record([SEA]));
    expect(change?.now).toStrictEqual([{ name: "At sea", times: null }]);
  });

  it("says a day added and a day taken out", () => {
    const short = record([SEA]);
    const long: SailingRecord = {
      ...short,
      days: [...short.days, { date: "2028-01-17", stops: [port("Nassau", "08:00", "17:00")] }],
    };
    expect(differences(short, long).map(({ head, date }) => [head, date])).toStrictEqual([
      ["A day added", "2028-01-17"],
    ]);
    expect(
      differences(long, short).map(({ head, was, now }) => [head, was.length, now.length]),
    ).toStrictEqual([["A day taken out", 1, 0]]);
  });

  it("says a day added in the middle of the itinerary, on its own date", () => {
    const shorter: SailingRecord = {
      ...record([SEA]),
      days: [
        { date: "2028-01-14", stops: [port("Miami, Florida", null, "16:00")] },
        { date: "2028-01-15", stops: [SEA] },
        { date: "2028-01-17", stops: [port("Miami, Florida", "07:00", null)] },
      ],
    };
    const middle: SailingRecord = {
      ...shorter,
      days: [
        { date: "2028-01-14", stops: [port("Miami, Florida", null, "16:00")] },
        { date: "2028-01-15", stops: [SEA] },
        { date: "2028-01-16", stops: [port("Nassau", "08:00", "17:00")] },
        { date: "2028-01-17", stops: [port("Miami, Florida", "07:00", null)] },
      ],
    };
    expect(
      differences(shorter, middle).map(({ head, date, was, now }) => [head, date, was, now]),
    ).toStrictEqual([
      [
        "A day added",
        "2028-01-16",
        [],
        [
          {
            name: "Nassau",
            times: [
              { verb: "Arrives", time: "8:00am", out: false },
              { verb: "Departs", time: "5:00pm", out: true },
            ],
          },
        ],
      ],
    ]);
  });

  it("names an itinerary with no code without brackets", () => {
    const before = record([SEA]);
    const after: SailingRecord = {
      ...before,
      itinerary: { code: " ", title: "7 Night Western Caribbean" },
    };
    expect(differences(before, after)).toStrictEqual([
      {
        head: "A different itinerary name",
        date: null,
        was: [{ name: "7 Night Caribbean (AU07C114)", times: null }],
        now: [{ name: "7 Night Western Caribbean", times: null }],
      },
    ]);
  });

  it("says the itinerary's name first, with no date, then the days in date order", () => {
    const before: SailingRecord = {
      ...record([port("Cozumel", "08:00", "17:00")]),
      days: [
        { date: "2028-01-16", stops: [port("Nassau", "08:00", "17:00")] },
        { date: "2028-01-15", stops: [port("Cozumel", "08:00", "17:00")] },
      ],
    };
    const after: SailingRecord = {
      ...before,
      itinerary: { code: "AU07C115", title: "7 Night Western Caribbean" },
      days: [
        { date: "2028-01-15", stops: [port("Roatán", "08:00", "17:00")] },
        { date: "2028-01-16", stops: [port("Nassau", "09:00", "17:00")] },
      ],
    };
    expect(differences(before, after).map(({ head, date }) => [head, date])).toStrictEqual([
      ["A different itinerary name", null],
      ["A different port", "2028-01-15"],
      ["A different time", "2028-01-16"],
    ]);
    expect(differences(before, after)[0]?.now).toStrictEqual([
      { name: "7 Night Western Caribbean (AU07C115)", times: null },
    ]);
  });
});

describe("dates", () => {
  it("names a date's weekday", () => {
    expect(weekdayOf("2028-01-14")).toBe("Friday");
    expect(weekdayOf("2026-12-20")).toBe("Sunday");
  });

  it("counts days on and back, across a month and a year", () => {
    expect(plusDays("2026-12-31", 1)).toBe("2027-01-01");
    expect(plusDays("2027-03-01", -1)).toBe("2027-02-28");
  });

  it("holds today and the six UTC days before it as news, and no day before them", () => {
    expect(isNews("2026-12-18", "2026-12-18")).toBe(true);
    expect(isNews("2026-12-12", "2026-12-18")).toBe(true);
    expect(isNews("2026-12-11", "2026-12-18")).toBe(false);
    expect(isNews("2026-12-19", "2026-12-18")).toBe(true);
  });
});
