// `nsh test` runs this file in a headless runner built with the app's crate.
// The backend lives in Rust (`localsearchpc-native`); this check exercises every layer
// end to end: the model starts, texts and a PDF are indexed, and the hybrid
// search ranks them.
import { expect, test } from "nsh/test";
import { LocalSearchPC } from "localsearchpc-native";

test("backend self-test", async () => {
  const payload = JSON.parse(await LocalSearchPC.request("/self-test", ""));
  const failed = (payload.checks ?? []).filter((check: { ok: boolean }) => !check.ok);
  expect(failed).toEqual([]);
  expect(payload.ok).toBe(true);
});
