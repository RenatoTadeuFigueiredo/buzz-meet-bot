// Google Meet through the person's own `buzz-meet` sign-in. The plugin never
// sees a Google token: each call starts one of the manifest's `buzz-meet`
// processes and reads its answer, the way Buzz's GitHub plugin uses `gh`.
//
// The CLI's contract (same as Buzz's own `buzz` CLI): JSON on stdout when it
// succeeds; on failure a non-zero exit and `{"error","message","retryable"}`
// on stderr, with exit code 1 usage, 2 network or Google, 3 auth, 4 other.
import type { Host } from "@buzz/author";

/** The `id`s of the manifest's `host.processes`. */
export type ProcessId = "create" | "status" | "auth" | "logout" | "settings";

type Spawn = NonNullable<Host["spawn"]>;

/** `buzz-meet` cannot run here: no desktop, or it isn't installed. */
export class CliUnavailable extends Error {}

/** `buzz-meet` ran and reported a failure. */
export class CliError extends Error {
  /** The CLI's category, such as `auth_error` or `network_error`. */
  readonly category: string;
  readonly retryable: boolean;

  constructor(message: string, category: string, retryable: boolean) {
    super(message);
    this.category = category;
    this.retryable = retryable;
  }

  /** No Google account is connected, or its sign-in expired. */
  get needsSignIn(): boolean {
    return this.category === "auth_error";
  }
}

/** What `buzz-meet create` prints. */
export type Meeting = Readonly<{
  type: "buzz.meet/v1";
  provider: "google-meet";
  meetingUri: string;
  topic: string | null;
  accessType: string;
  owner: string | null;
  /** What Meet starts automatically in this meeting; absent from an older CLI. */
  transcription?: boolean;
  smartNotes?: boolean;
  recording?: boolean;
  /** Something the person should read, such as Google refusing the transcript. */
  notice?: string | null;
}>;

/** What `buzz-meet settings` prints: what new meetings start automatically. */
export type Defaults = Readonly<{
  transcription: boolean;
  smartNotes: boolean;
  recording: boolean;
}>;

/** The `buzz-meet settings` flag that sets each one. */
export const SETTING_FLAGS = {
  transcription: "transcribe",
  smartNotes: "notes",
  recording: "record",
} as const satisfies Record<keyof Defaults, string>;

/** Check `settings`' answer before it reaches the card. */
export function parseDefaults(value: unknown): Defaults {
  const defaults = value as Partial<Defaults> | null;
  if (
    !defaults ||
    typeof defaults.transcription !== "boolean" ||
    typeof defaults.smartNotes !== "boolean" ||
    typeof defaults.recording !== "boolean"
  ) {
    throw new CliError("buzz-meet returned unexpected settings.", "error", false);
  }
  return defaults as Defaults;
}

/** What `buzz-meet status` and `buzz-meet auth` print. */
export type Status = Readonly<{
  connected: boolean;
  email: string | null;
  store?: string;
}>;

export type Output = Readonly<{
  stdout: string;
  stderr: string;
  code: number | null;
}>;

const MEET_URL = /^https:\/\/meet\.google\.com\/[a-z]{3}-[a-z]{4}-[a-z]{3}$/;

/** Turn one finished run into its JSON answer, or throw what went wrong. */
export function parseOutput<T>(output: Output): T {
  if (output.code === 0) {
    try {
      return JSON.parse(output.stdout) as T;
    } catch {
      throw new CliError("buzz-meet printed something that is not JSON.", "error", false);
    }
  }
  // The CLI's error is its last stderr line; warnings may come before it.
  const line = output.stderr.trim().split("\n").at(-1) ?? "";
  let reported: { error?: unknown; message?: unknown; retryable?: unknown } | undefined;
  try {
    reported = JSON.parse(line);
  } catch {
    // Not the CLI's JSON: report the raw text below.
  }
  if (reported && typeof reported.message === "string") {
    fail(
      reported.message,
      typeof reported.error === "string" ? reported.error : "error",
      reported.retryable === true,
    );
  }
  const detail = output.stderr.trim() || `exit code ${output.code ?? "signal"}`;
  return fail(`buzz-meet failed: ${detail.slice(0, 300)}`, "error", false);
}

function fail(message: string, category: string, retryable: boolean): never {
  throw new CliError(message, category, retryable);
}

/** Check `create`'s answer before any of it reaches a draft. */
export function parseMeeting(value: unknown): Meeting {
  const meeting = value as Partial<Meeting> | null;
  if (
    !meeting ||
    meeting.type !== "buzz.meet/v1" ||
    typeof meeting.meetingUri !== "string" ||
    !MEET_URL.test(meeting.meetingUri)
  ) {
    throw new CliError("buzz-meet returned an unexpected meeting.", "error", false);
  }
  return meeting as Meeting;
}

/** The text put in the draft: the plain link, so every client can use it. */
export function draftText(meeting: Meeting): string {
  return `Google Meet: ${meeting.meetingUri}`;
}

/** Whether `url` is a Google Meet room link, such as meet.google.com/abc-defg-hij. */
export function isMeetLink(url: string): boolean {
  return MEET_URL.test(url.replace(/[?#].*$/, ""));
}

/** The room code of a Meet link, such as `abc-defg-hij`. */
export function meetCode(url: string): string {
  return url.replace(/[?#].*$/, "").split("/").pop() ?? "";
}

/** Runs one declared `buzz-meet` process to its end and returns its JSON. */
export async function runCli<T>(
  spawn: Spawn | undefined,
  id: ProcessId,
  {
    args = [],
    timeoutMs,
    signal,
  }: { args?: readonly string[]; timeoutMs: number; signal?: AbortSignal },
): Promise<T> {
  if (!spawn) throw new CliUnavailable("Meet Links needs the Buzz desktop app.");
  signal?.throwIfAborted();
  let stdout = "";
  let stderr = "";
  let process: Awaited<ReturnType<Spawn>>;
  try {
    process = await spawn(id, {
      args,
      onStdout: (data) => {
        stdout += data;
      },
      onStderr: (data) => {
        stderr += data;
      },
    });
  } catch (error) {
    throw new CliUnavailable(
      `buzz-meet could not start (${error instanceof Error ? error.message : String(error)}). Is it installed and on your PATH?`,
    );
  }
  const limit = AbortSignal.timeout(timeoutMs);
  const abort = AbortSignal.any(signal ? [signal, limit] : [limit]);
  const stop = () => void process.kill();
  abort.addEventListener("abort", stop, { once: true });
  try {
    if (abort.aborted) {
      stop();
      abort.throwIfAborted();
    }
    await process.end();
    const code = await process.exited;
    abort.throwIfAborted();
    return parseOutput<T>({ stdout, stderr, code });
  } finally {
    abort.removeEventListener("abort", stop);
  }
}
