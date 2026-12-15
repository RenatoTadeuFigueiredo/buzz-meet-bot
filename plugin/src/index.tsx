// Meet Links for Buzz. A composer button creates a Google Meet in the person's
// own Google account and sends its link to the conversation. A Settings card
// connects that account, and Meet links in messages get a Join card.
//
// The link goes out as the person's own message, so it is signed by them and
// every client, mobile and web included, sees a plain link.
import type {
  ComposerToolProps,
  Context,
  Host,
} from "@buzz/author";
import type { ComponentType, ReactNode } from "react";
import {
  CliError,
  CliUnavailable,
  type Defaults,
  draftText,
  isMeetLink,
  meetCode,
  parseDefaults,
  parseMeeting,
  runCli,
  SETTING_FLAGS,
  type Status,
} from "./cli.ts";
import { postMessage, type Messages } from "./post.ts";

export const inject = ["react", "conversation", "settingsCards", "host"];

const SETTINGS_ID = "account";
const CREATE_TIMEOUT_MS = 45_000;
const STATUS_TIMEOUT_MS = 10_000;
// After an update macOS asks for the keychain password before `buzz-meet` can
// answer. The Settings card is the first thing to hit that prompt, so its
// check gives the person time to type instead of ending the process.
const KEYCHAIN_TIMEOUT_MS = 90_000;
// A check that takes this long is probably waiting on that prompt.
const KEYCHAIN_HINT_AFTER_MS = 2_000;
// The CLI waits up to five minutes for the browser sign-in.
const AUTH_TIMEOUT_MS = 330_000;

/** Optional host services, read with `ctx.reflect.get`; older hosts lack them. */
type Notices = {
  show(
    notice: { title: string; description?: string },
    options?: { signal?: AbortSignal },
  ): Promise<string | undefined>;
};
/** The host's own controls. Older hosts lack some, so each use has a plain fallback. */
type Control = ComponentType<Record<string, unknown>>;
type Ui = {
  IconButton?: Control;
  Button?: Control;
  Input?: Control;
  Field?: Control;
  SettingsGroup?: Control;
  PreferenceRow?: Control;
  SwitchPreferenceRow?: Control;
};
/** `registerLinkPreview` is newer than the author types this plugin builds against. */
type LinkPreviews = {
  registerLinkPreview?: (renderer: {
    id: string;
    title: string;
    matches(url: string): boolean;
    component: ComponentType<{ url: string; open(): boolean }>;
  }) => void;
};

export function apply(ctx: Context) {
  const React = ctx.react;
  // `writeClipboardText` is newer than the author types; older hosts lack it.
  const host = ctx.host as Host & { writeClipboardText?(text: string): Promise<void> };
  const spawn = host.spawn?.bind(host);
  const notices = ctx.reflect.get("notices") as Notices | undefined;
  const ui = ctx.reflect.get("ui") as Ui | undefined;

  /** Shows a notice; false on hosts without the optional `notices` service,
   * so the caller can show the message itself. */
  function tell(title: string, description?: string): boolean {
    if (!notices) return false;
    void notices.show({ title, ...(description && { description }) });
    return true;
  }

  /** A notice for `error`; `failed` titles anything that isn't a known case. */
  function explain(
    error: unknown,
    failed = "Could not create the meeting",
  ): { title: string; description: string } {
    if (error instanceof CliUnavailable) {
      return {
        title: "Install buzz-meet to start meetings",
        description: `${error.message} Get it from github.com/RenatoTadeuFigueiredo/buzz-meet-bot/releases.`,
      };
    }
    if (error instanceof CliError && error.needsSignIn) {
      return {
        title: "Connect your Google account",
        description: "Open Settings → Meet Links and choose Connect Google account.",
      };
    }
    if (error instanceof DOMException && error.name === "TimeoutError") {
      return { title: "Google Meet took too long", description: "Try again." };
    }
    return {
      title: failed,
      description: error instanceof Error ? error.message : String(error),
    };
  }

  function VideoIcon() {
    return (
      <svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true" fill="none"
        stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
        <rect x="2" y="6" width="14" height="12" rx="2" />
        <path d="M16 10l6-3v10l-6-3z" />
      </svg>
    );
  }

  function MeetTool({
    disabled,
    insertText,
    focus,
    session,
    channelId,
    threadRootId,
  }: ComposerToolProps) {
    const [busy, setBusy] = React.useState(false);
    // Shown on the button itself when the host has no `notices` service.
    const [problem, setProblem] = React.useState<string>();
    const label = busy ? "Creating Google Meet…" : (problem ?? "Start a Google Meet and send the link");

    async function start() {
      setBusy(true);
      setProblem(undefined);
      try {
        const meeting = parseMeeting(
          await runCli(spawn, "create", { timeoutMs: CREATE_TIMEOUT_MS }),
        );
        const text = draftText(meeting);
        // What the person should read about this meeting, such as Google
        // refusing the transcript. It does not stop the link from going out.
        if (meeting.notice && !tell("Google Meet", meeting.notice)) setProblem(meeting.notice);
        // Where the person clicked, even if they moved on while Google answered.
        const to = {
          channelId,
          threadRootId,
          channelType: session.channels.get?.(channelId)?.channelType,
        };
        let sent = false;
        try {
          sent = await postMessage(session.messages as Messages | undefined, to, text);
        } catch {
          // The host refused the message (a read-only channel, say). The
          // meeting exists, so hand the link over below instead of losing it.
        }
        if (sent) return;
        // A host that doesn't let tools send gets the link in the draft.
        if (insertText(text)) {
          focus();
          return;
        }
        // The composer moved on (another chat, or read-only) while we waited.
        await host.writeClipboardText?.(meeting.meetingUri);
        if (!tell("Meeting created", `${meeting.meetingUri} (copied to the clipboard)`))
          setProblem(`Meeting created and copied: ${meeting.meetingUri}`);
      } catch (error) {
        const { title, description } = explain(error);
        if (!tell(title, description)) setProblem(`${title}: ${description}`);
      } finally {
        setBusy(false);
      }
    }

    const props = {
      type: "button" as const,
      "aria-label": label,
      title: label,
      "aria-busy": busy,
      disabled: disabled || busy,
      onClick: () => void start(),
    };
    // Same control and props as Buzz's own composer tools (Voice Notes):
    // the icon goes in `icon`, not in children.
    const IconButton = ui?.IconButton;
    return IconButton ? (
      <IconButton size="sm" icon={<VideoIcon />} {...props} />
    ) : (
      <button
        {...props}
        style={{
          display: "inline-grid",
          placeItems: "center",
          width: "2rem",
          height: "2rem",
          padding: 0,
          border: "none",
          borderRadius: "999px",
          background: "transparent",
          color: "inherit",
        }}
      >
        <VideoIcon />
      </button>
    );
  }

  ctx.conversation.registerTool({
    id: "start",
    title: "Meet Links",
    order: 20,
    component: MeetTool,
  });

  function Row({ children }: { children: ReactNode }) {
    return (
      <div style={{ display: "flex", flexWrap: "wrap", gap: "var(--space-2)", alignItems: "center" }}>
        {children}
      </div>
    );
  }

  const MUTED = { color: "color-mix(in srgb, currentColor 65%, transparent)" } as const;
  const STACK = { display: "flex", flexDirection: "column", gap: "var(--space-2)" } as const;

  /** A group of settings rows, divided the way the host's own settings are. */
  function Group({ children }: { children: ReactNode }) {
    const SettingsGroup = ui?.SettingsGroup;
    return SettingsGroup ? <SettingsGroup>{children}</SettingsGroup> : <div style={STACK}>{children}</div>;
  }

  function Action({
    children,
    onClick,
    disabled,
    loading,
    variant = "subtle",
  }: {
    children: ReactNode;
    onClick(): void;
    disabled?: boolean;
    loading?: boolean;
    variant?: "prominent" | "subtle";
  }) {
    const Button = ui?.Button;
    return Button ? (
      <Button variant={variant} size="sm" disabled={disabled} loading={loading} onClick={onClick}>
        {children}
      </Button>
    ) : (
      <button type="button" disabled={disabled || loading} onClick={onClick}>
        {children}
      </button>
    );
  }

  /** One row: a title, a line under it, and a control or value at the end. */
  function InfoRow({
    title,
    subtitle,
    trailing,
  }: {
    title: ReactNode;
    subtitle?: ReactNode;
    trailing?: ReactNode;
  }) {
    const PreferenceRow = ui?.PreferenceRow;
    if (PreferenceRow) return <PreferenceRow title={title} subtitle={subtitle} trailing={trailing} />;
    return (
      <div style={{ display: "flex", gap: "var(--space-2)", alignItems: "center" }}>
        <div style={{ flex: "1 1 auto", minWidth: 0 }}>
          <div>{title}</div>
          {subtitle && <div style={MUTED}>{subtitle}</div>}
        </div>
        {trailing}
      </div>
    );
  }

  function Toggle({
    label,
    description,
    checked,
    disabled,
    onChange,
  }: {
    label: string;
    description: string;
    checked: boolean;
    disabled: boolean;
    onChange(on: boolean): void;
  }) {
    const SwitchPreferenceRow = ui?.SwitchPreferenceRow;
    if (SwitchPreferenceRow) {
      return (
        <SwitchPreferenceRow
          label={label}
          description={description}
          checked={checked}
          disabled={disabled}
          onCheckedChange={onChange}
        />
      );
    }
    return (
      <InfoRow
        title={label}
        subtitle={description}
        trailing={
          <input
            type="checkbox"
            aria-label={label}
            checked={checked}
            disabled={disabled}
            onChange={(event) => onChange(event.currentTarget.checked)}
          />
        }
      />
    );
  }

  const OPTION_ROWS: readonly (readonly [keyof Defaults, string, string])[] = [
    ["transcription", "Transcript", "What was said, as a document in your Google Drive."],
    ["smartNotes", "Notes by Gemini", "A summary with next steps, written by Gemini."],
    ["recording", "Video recording", "A video of the call, saved to your Google Drive."],
  ];

  /** What the person's new meetings start automatically. */
  function MeetingOptions() {
    const [options, setOptions] = React.useState<Defaults>();
    const [problem, setProblem] = React.useState<{ text: string; outdated: boolean }>();
    const [saving, setSaving] = React.useState(false);

    /** Runs `buzz-meet settings` and shows its answer; false when it failed. */
    const run = React.useCallback(async (args: readonly string[], signal?: AbortSignal) => {
      try {
        const answer = await runCli(spawn, "settings", {
          args,
          timeoutMs: STATUS_TIMEOUT_MS,
          ...(signal && { signal }),
        });
        setOptions(parseDefaults(answer));
        setProblem(undefined);
        return true;
      } catch (error) {
        if (signal?.aborted) return false;
        setProblem({
          text: explain(error, "buzz-meet failed").description,
          // A buzz-meet from before `settings` existed rejects it as a usage error.
          outdated: error instanceof CliError && error.category === "user_error",
        });
        return false;
      }
    }, []);

    React.useEffect(() => {
      const controller = new AbortController();
      void run([], controller.signal);
      return () => controller.abort();
    }, [run]);

    async function set(key: keyof Defaults, on: boolean) {
      const before = options;
      // Show the choice at once, and put it back if it could not be saved.
      setOptions((current) => current && { ...current, [key]: on });
      setSaving(true);
      if (!(await run([`--${SETTING_FLAGS[key]}`, on ? "on" : "off"]))) setOptions(before);
      setSaving(false);
    }

    if (!options) {
      if (!problem) return null;
      if (problem.outdated) {
        return (
          <p role="alert">
            Update <code>buzz-meet</code> to choose what your meetings start automatically.
          </p>
        );
      }
      return (
        <Group>
          <InfoRow
            title="Could not read your meeting options"
            subtitle={problem.text}
            trailing={<Action onClick={() => void run([])}>Try again</Action>}
          />
        </Group>
      );
    }
    return (
      <div style={STACK}>
        <h3 style={{ margin: 0 }}>When a meeting starts</h3>
        <Group>
          {OPTION_ROWS.map(([key, label, description]) => (
            <Toggle
              key={key}
              label={label}
              description={description}
              checked={options[key]}
              disabled={saving}
              onChange={(on) => void set(key, on)}
            />
          ))}
        </Group>
        <p style={{ ...MUTED, margin: 0 }}>
          Google Meet starts these automatically and tells everyone in the call. Your choice
          applies to meetings you start from now on. These features need a Google Workspace
          plan that includes them.
        </p>
        {problem && <p role="alert">Not saved: {problem.text}</p>}
      </div>
    );
  }

  /** The card's frame: what the plugin does, then its rows. */
  function Card({ children }: { children?: ReactNode }) {
    return (
      <section style={{ ...STACK, gap: "var(--space-panel-inset)" }}>
        <p style={{ ...MUTED, margin: 0 }}>
          Start a Google Meet from the composer. Meetings are created in your own Google
          account, so you are the host. Your sign-in stays in this computer's keychain;
          Buzz never sees it.
        </p>
        {children}
      </section>
    );
  }
  function GoogleMeetSettings() {
    const [status, setStatus] = React.useState<Status | "loading" | Error>("loading");
    const [slow, setSlow] = React.useState(false);
    const [clientFile, setClientFile] = React.useState("");
    const [working, setWorking] = React.useState<"auth" | "logout" | null>(null);
    // The last Connect or Disconnect failure, shown in the card.
    const [failure, setFailure] = React.useState<string>();

    const refresh = React.useCallback(async (signal?: AbortSignal) => {
      const hint = setTimeout(() => setSlow(true), KEYCHAIN_HINT_AFTER_MS);
      try {
        setStatus(
          await runCli<Status>(spawn, "status", {
            timeoutMs: KEYCHAIN_TIMEOUT_MS,
            ...(signal && { signal }),
          }),
        );
      } catch (error) {
        if (!signal?.aborted) setStatus(error instanceof Error ? error : new Error(String(error)));
      } finally {
        clearTimeout(hint);
        setSlow(false);
      }
    }, []);

    React.useEffect(() => {
      const controller = new AbortController();
      void refresh(controller.signal);
      return () => controller.abort();
    }, [refresh]);

    async function connect() {
      setWorking("auth");
      setFailure(undefined);
      try {
        const path = clientFile.trim();
        await runCli<Status>(spawn, "auth", {
          args: path ? [`--client-file=${path}`] : [],
          timeoutMs: AUTH_TIMEOUT_MS,
        });
      } catch (error) {
        const { title, description } = explain(error, "Could not connect Google");
        setFailure(`${error instanceof CliError && error.needsSignIn ? "Sign-in failed" : title}: ${description}`);
      } finally {
        setWorking(null);
        void refresh();
      }
    }

    async function disconnect() {
      setWorking("logout");
      setFailure(undefined);
      try {
        await runCli<Status>(spawn, "logout", { timeoutMs: STATUS_TIMEOUT_MS * 3 });
      } catch (error) {
        const { title, description } = explain(error, "Could not disconnect");
        setFailure(`${title}: ${description}`);
      } finally {
        setWorking(null);
        void refresh();
      }
    }

    const failureNote = failure && <p role="alert">{failure}</p>;

    if (status === "loading") {
      return (
        <Card>
          <Group>
            <InfoRow
              title="Google account"
              subtitle={
                slow
                  ? "If macOS asks for your keychain password, enter it and choose Always Allow."
                  : "Checking…"
              }
            />
          </Group>
        </Card>
      );
    }
    if (status instanceof CliUnavailable) {
      return (
        <Card>
          <Group>
            <InfoRow
              title="buzz-meet is not installed"
              subtitle={
                <>
                  {status.message} Install it from{" "}
                  <code>github.com/RenatoTadeuFigueiredo/buzz-meet-bot/releases</code>, then reopen
                  this page.
                </>
              }
            />
          </Group>
        </Card>
      );
    }
    if (status instanceof Error) {
      return (
        <Card>
          <Group>
            <InfoRow
              title="Could not check your Google connection"
              subtitle={status.message}
              trailing={<Action onClick={() => { setStatus("loading"); void refresh(); }}>Try again</Action>}
            />
          </Group>
        </Card>
      );
    }
    if (status.connected) {
      return (
        <Card>
          <Group>
            <InfoRow
              title="Google account"
              subtitle={status.email ?? "Connected"}
              trailing={
                <Action
                  disabled={working !== null}
                  loading={working === "logout"}
                  onClick={() => void disconnect()}
                >
                  Disconnect
                </Action>
              }
            />
          </Group>
          {failureNote}
          <MeetingOptions />
        </Card>
      );
    }
    const Field = ui?.Field;
    const Input = ui?.Input;
    const fileLabel = "OAuth client file";
    const fileHelp =
      "Your organisation's Google Cloud Desktop app client, usually client_secret_….json.";
    const filePlaceholder = "~/Downloads/client_secret_….json";
    return (
      <Card>
        <h3 style={{ margin: 0 }}>Connect your Google account</h3>
        {Field && Input ? (
          <Field label={fileLabel} description={fileHelp}>
            <Input
              value={clientFile}
              placeholder={filePlaceholder}
              onValueChange={(value: string) => setClientFile(value)}
            />
          </Field>
        ) : (
          <label style={STACK}>
            <span>{fileLabel}</span>
            <input
              type="text"
              placeholder={filePlaceholder}
              value={clientFile}
              onChange={(event) => setClientFile(event.currentTarget.value)}
            />
            <span style={MUTED}>{fileHelp}</span>
          </label>
        )}
        <div>
          <Action
            variant="prominent"
            disabled={working !== null}
            loading={working === "auth"}
            onClick={() => void connect()}
          >
            {working === "auth" ? "Finish signing in in your browser…" : "Connect Google account"}
          </Action>
        </div>
        {failureNote}
      </Card>
    );
  }

  ctx.settingsCards.register({
    id: SETTINGS_ID,
    title: "Meet Links",
    component: GoogleMeetSettings,
  });

  const conversation = ctx.conversation as typeof ctx.conversation & LinkPreviews;
  if (typeof conversation.registerLinkPreview === "function") {
    conversation.registerLinkPreview({
      id: "join",
      title: "Meet Links",
      matches: isMeetLink,
      // Like Buzz's own web preview card: the whole card is the link. The host
      // gets the click first (`open()`); when it doesn't take it, the link
      // opens in the browser as any external link does.
      component: ({ url, open }: { url: string; open(): boolean }) => (
        <a
          className="ui-card"
          href={url}
          target="_blank"
          rel="noopener noreferrer"
          aria-label={`Join Google Meet ${meetCode(url)}`}
          onClick={(event) => {
            if (!event.metaKey && !event.ctrlKey && !event.shiftKey && !event.altKey && open())
              event.preventDefault();
          }}
          style={{
            display: "block",
            padding: "var(--space-2) var(--space-panel-inset)",
            color: "inherit",
            textDecoration: "none",
          }}
        >
          <Row>
            <VideoIcon />
            <span style={{ flex: "1 1 auto" }}>
              <strong>Google Meet</strong> · {meetCode(url)}
            </span>
            <span
              aria-hidden="true"
              style={{
                padding: "0.35rem 0.9rem",
                borderRadius: "999px",
                border: "1px solid color-mix(in srgb, currentColor 25%, transparent)",
              }}
            >
              Join
            </span>
          </Row>
        </a>
      ),
    });
  }
}
