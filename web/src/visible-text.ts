// The text a browser draws for a Svelte component, read from the component's own compiled client
// output (E0.12-T03-S04, D260), so that a test can compare a page's words with another version's.
// RFC 2119 keywords; the capitals are load-bearing.
//
// - **It reads what Svelte builds, not the source**: the template strings the client compiler
//   emits, which hold the whitespace Svelte keeps. The source's own line breaks, indentation and
//   the whitespace Svelte drops at an element's edges therefore do not count, as in a browser.
// - **It collapses a run of white space to one space, as CSS does**, and trims a block's edges; a
//   space inside an inline element, such as before a full stop, is kept and so is a difference.
// - **A block boundary is a line break**, so a page that wraps its blocks in other blocks has the
//   same text as one that does not.
import { compile } from "svelte/compiler";

const BLOCK = /<\/?(?:p|li|ul|ol|h1|h2|h3|div|section)\b[^>]*>/gu;
const BOUNDARY = "\u0001";

/** The text of the component whose source is `source`: one line a block, each as a browser lays it. */
export function visibleText(source: string): string {
  const { js } = compile(source, { generate: "client", filename: "Page.svelte" });
  let html = "";
  for (const match of js.code.matchAll(/from_html\(\s*`(?<template>[^`]*)`/gu)) {
    html += match.groups?.["template"] ?? "";
  }
  return html
    .replaceAll(/<!--.*?-->/gsu, "")
    .replaceAll(BLOCK, BOUNDARY)
    .replaceAll(/<[^>]+>/gu, "")
    .replaceAll("&amp;", "&")
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replaceAll("&#39;", "'")
    .replaceAll(/[ \t\r\n]+/gu, " ")
    .split(BOUNDARY)
    .map((line) => line.trim())
    .filter((line) => line !== "")
    .join("\n");
}
