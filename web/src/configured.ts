// This instance's frontend configuration, as the build wrote it into the bundle (E0.9-T01-S01).
// RFC 2119 keywords; the capitals are load-bearing.
//
// `vite.config.ts` reads the instance's values from `ITINERARYWATCH_INSTANCE`, checks them
// (`instance.ts`), and replaces `ITINERARYWATCH_WEB_INSTANCE` below with the app's part of them, so
// that the page holds the values and reads no file or variable at run time. Only `main.ts` MAY
// import this module: a test has no build to write it, and tests `instance.ts` instead.
import type { Instance } from "./instance.ts";

declare const ITINERARYWATCH_WEB_INSTANCE: Instance;

/** This instance's configuration, checked by the build. */
export const instance: Instance = ITINERARYWATCH_WEB_INSTANCE;
