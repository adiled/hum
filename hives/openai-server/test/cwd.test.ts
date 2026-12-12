// X-Hum-Cwd: where a caller's conversation builds, taken only when the
// server's config says `trustCallerCwd`.

import { describe, expect, test } from "bun:test";
import type { IncomingMessage } from "node:http";
import { cwdOf, HttpError } from "../src/http.ts";

const req = (headers: Record<string, string | string[]>) => ({ headers }) as unknown as IncomingMessage;
const failed = (fn: () => unknown): HttpError => {
  try {
    fn();
  } catch (e) {
    if (e instanceof HttpError) return e;
    throw e;
  }
  throw new Error("it did not fail");
};

describe("X-Hum-Cwd", () => {
  test("a hum address goes on as it is", () => {
    expect(cwdOf(req({ "x-hum-cwd": "hum://workstation/srv/app" }), true)).toBe("hum://workstation/srv/app");
    expect(cwdOf(req({ "x-hum-cwd": "hum:///tmp" }), true)).toBe("hum:///tmp");
  });

  test("an absolute path is a place on this humd", () => {
    expect(cwdOf(req({ "x-hum-cwd": " /srv/app " }), true)).toBe("hum:///srv/app");
  });

  test("without the header, or with it empty, the conversation names no place", () => {
    expect(cwdOf(req({}), true)).toBeUndefined();
    expect(cwdOf(req({ "x-hum-cwd": "  " }), true)).toBeUndefined();
    expect(cwdOf(req({}), false)).toBeUndefined();
  });

  test("a server that does not trust a caller's cwd refuses it with a 403 that says how to", () => {
    const e = failed(() => cwdOf(req({ "x-hum-cwd": "/tmp" }), false));
    expect(e.status).toBe(403);
    expect(e.code).toBe("cwd_untrusted");
    expect(e.message).toContain("OPENAI_SERVER_TRUST_CALLER_CWD");
  });

  test("anything else is a 400", () => {
    for (const said of ["relative/path", "~/app", "https://example.com/x"]) {
      const e = failed(() => cwdOf(req({ "x-hum-cwd": said }), true));
      expect(e.status).toBe(400);
      expect(e.param).toBe("X-Hum-Cwd");
    }
  });
});
