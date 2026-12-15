import assert from "node:assert/strict";
import { test } from "node:test";
import {
  CliError,
  CliUnavailable,
  draftText,
  isMeetLink,
  meetCode,
  parseDefaults,
  parseMeeting,
  parseOutput,
  runCli,
} from "./cli.ts";

const meeting = {
  type: "buzz.meet/v1",
  provider: "google-meet",
  meetingUri: "https://meet.google.com/abc-defg-hij",
  topic: null,
  accessType: "TRUSTED",
  owner: "ana@example.com",
};

test("a successful run returns the CLI's JSON", () => {
  const out = parseOutput({ stdout: `${JSON.stringify(meeting)}\n`, stderr: "", code: 0 });
  assert.equal(draftText(parseMeeting(out)), "Google Meet: https://meet.google.com/abc-defg-hij");
});

test("a failed run raises the CLI's error category", () => {
  const stderr =
    'warning: something\n{"error":"auth_error","message":"auth error: no Google account connected","retryable":false}\n';
  assert.throws(
    () => parseOutput({ stdout: "", stderr, code: 3 }),
    (error: unknown) =>
      error instanceof CliError && error.needsSignIn && error.message.includes("no Google account"),
  );
});

test("a failure without the CLI's JSON keeps the raw text", () => {
  assert.throws(
    () => parseOutput({ stdout: "", stderr: "Segmentation fault", code: null }),
    /buzz-meet failed: Segmentation fault/,
  );
});

test("only real Meet rooms reach the draft", () => {
  assert.throws(() => parseMeeting({ ...meeting, meetingUri: "https://evil.example/abc-defg-hij" }));
  assert.throws(() => parseMeeting({ ...meeting, type: "other" }));
  assert.throws(() => parseMeeting(null));
});

test("Meet links are recognised with or without a query", () => {
  assert.ok(isMeetLink("https://meet.google.com/abc-defg-hij"));
  assert.ok(isMeetLink("https://meet.google.com/abc-defg-hij?authuser=1"));
  assert.ok(!isMeetLink("https://meet.google.com/landing"));
  assert.ok(!isMeetLink("https://meet.google.com.evil.example/abc-defg-hij"));
  assert.equal(meetCode("https://meet.google.com/abc-defg-hij?authuser=1"), "abc-defg-hij");
});

test("without host processes the CLI is reported unavailable", async () => {
  await assert.rejects(runCli(undefined, "status", { timeoutMs: 1000 }), CliUnavailable);
});

test("runCli passes the caller's arguments and reads both streams", async () => {
  let seen: { id: string; args: readonly string[] | undefined } | undefined;
  const spawn = async (
    id: string,
    options?: { args?: readonly string[]; onStdout?(d: string): void; onStderr?(d: string): void },
  ) => {
    seen = { id, args: options?.args };
    options?.onStdout?.('{"connected":true,');
    options?.onStdout?.('"email":"ana@example.com"}');
    return {
      write: async () => {},
      end: async () => {},
      kill: async () => {},
      exited: Promise.resolve(0),
    };
  };
  const status = await runCli<{ email: string }>(spawn, "auth", {
    args: ["--client-file=/tmp/c.json"],
    timeoutMs: 1000,
  });
  assert.equal(status.email, "ana@example.com");
  assert.deepEqual(seen, { id: "auth", args: ["--client-file=/tmp/c.json"] });
});

test("a process that outlives its deadline is killed", async () => {
  let killed = false;
  const spawn = async () => ({
    write: async () => {},
    end: async () => {},
    kill: async () => {
      killed = true;
    },
    exited: new Promise<number | null>((resolve) => setTimeout(() => resolve(null), 200)),
  });
  await assert.rejects(runCli(spawn, "create", { timeoutMs: 20 }), { name: "TimeoutError" });
  assert.ok(killed);
});

test("settings are checked before they reach the card", () => {
  const ok = { transcription: true, smartNotes: true, recording: false };
  assert.deepEqual(parseDefaults(ok), ok);
  assert.throws(() => parseDefaults({ transcription: true }), CliError);
  assert.throws(() => parseDefaults(null), CliError);
});
