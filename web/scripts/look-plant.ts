// The faults the look check plants (E0.12-T02-S02), so that a pass is believed only once each kind
// has been seen to fail. RFC 2119 keywords; the capitals are load-bearing.
//
// `plantStyle` and `plantMarkup` run in the page, through Playwright's `evaluate`, which sends
// their source to the browser: **each MUST be self-contained**, using nothing declared outside it.

/** The faults `--plant` can plant, each a kind the check MUST find, in the shell's own DOM. */
export const PLANTS = [
  "contrast",
  "size",
  "body",
  "link",
  "control",
  "covered",
  "overflow",
  "broken",
  "capital",
  "h1",
  "no-h1",
  "edge",
  "skip",
  "csp",
  "nav-link",
  "nav-edge",
  "lone-link",
  "link-pair",
  "sentence-link",
] as const;

/**
 * Plant `fault` if it is a change of style, or `no-h1`, which takes the page's heading away. Runs in
 * the page: it MUST be self-contained.
 */
export function plantStyle(fault: string): void {
  // A loaded page with its heading taken away, which MUST be found: only a loading state's shape
  // of a heading not known yet stands in for one.
  if (fault === "no-h1") {
    for (const heading of document.querySelectorAll("h1")) {
      heading.remove();
    }
    return;
  }
  const link = document.querySelector<HTMLElement>("footer a");
  const style: Record<string, readonly [HTMLElement | null, Readonly<Record<string, string>>]> = {
    // #777777 is under 4.5:1 on the light page and on the dark one, so it fails as large text too.
    contrast: [link, { color: "#777777" }],
    size: [link, { "font-size": "16px" }],
    body: [document.querySelector("main"), { "font-size": "19px" }],
    link: [link, { display: "inline" }],
    edge: [document.querySelector(".brand"), { "margin-left": "6px" }],
    skip: [document.querySelector(".skip"), { top: "-10rem" }],
    // The signed-in header's: a link under 48px, which the row would otherwise stretch back to the
    // height of its other links, and the navigation past the column's edge.
    "nav-link": [
      document.querySelector(".site nav a"),
      { "min-height": "0", "align-self": "flex-start", height: "24px" },
    ],
    "nav-edge": [document.querySelector(".site nav"), { transform: "translateX(3rem)" }],
  };
  const [element, declarations] = style[fault] ?? [null, {}];
  for (const [name, value] of Object.entries(declarations)) {
    element?.style.setProperty(name, value, "important");
  }
}

/** Plant `fault` if it is something added to the shell. Runs in the page: self-contained. */
export function plantMarkup(fault: string): void {
  const footer = document.querySelector("footer");
  const link = footer?.querySelector("a")?.getBoundingClientRect();
  const markup: Record<string, string> = {
    control: '<button type="button">Planted</button>',
    covered: "<div>Planted</div>",
    overflow: "<div>Planted</div>",
    broken: "<div>Disembarkation</div>",
    capital: "<p>planted, a line in lower case</p>",
    h1: "<h1>A second heading</h1>",
    // A style attribute, which the Content Security Policy MUST refuse.
    csp: '<p style="color: red">Planted inline style</p>',
  };
  // D256's exemption, both ways, in the page. A link that stands alone, under 48px, and a pair of
  // links with only a dot between them are not inside a sentence, so each is found. A link inside a
  // real sentence is exempt from the size alone: **`sentence-link` is the one fault that MUST
  // pass**, which shows the exemption at work in the browser.
  const inMain: Readonly<Record<string, string>> = {
    "lone-link": '<p><a href="/">Planted alone</a>.</p>',
    "link-pair": '<p><a href="/">Change</a> · <a href="/">Remove</a></p>',
    "sentence-link": '<p>Read the <a href="/">Policy</a> first.</p>',
  };
  if (inMain[fault] !== undefined) {
    document.querySelector("main")?.insertAdjacentHTML("afterbegin", inMain[fault]);
    return;
  }
  footer?.insertAdjacentHTML("beforeend", markup[fault] ?? "");
  const added = footer?.lastElementChild;
  if (!(added instanceof HTMLElement) || markup[fault] === undefined) {
    return;
  }
  if (fault === "control") {
    added.style.minHeight = "40px";
  } else if (fault === "covered" && link !== undefined) {
    Object.assign(added.style, {
      position: "absolute",
      left: `${link.left + scrollX}px`,
      top: `${link.top + scrollY}px`,
      width: "10px",
      height: `${link.height}px`,
    });
  } else if (fault === "overflow") {
    added.style.width = "150vw";
  } else if (fault === "broken") {
    added.style.width = "4em";
  }
}
