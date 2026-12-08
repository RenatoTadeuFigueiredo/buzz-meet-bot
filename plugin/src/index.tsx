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
  draftText,
  isMeetLink,
  meetCode,
  parseMeeting,
  runCli,
  type Status,
} from "./cli.ts";
import { postMessage, type Messages } from "./post.ts";

export const inject = ["react", "conversation", "settingsCards", "host"];

const SETTINGS_ID = "account";
const CREATE_TIMEOUT_MS = 45_000;
const STATUS_TIMEOUT_MS = 10_000;
// The CLI waits up to five minutes for the browser sign-in.
const AUTH_TIMEOUT_MS = 330_000;

/** Optional host services, read with `ctx.reflect.get`; older hosts lack them. */
type Notices = {
  show(
    notice: { title: string; description?: string },
    options?: { signal?: AbortSignal },
  ): Promise<string | undefined>;
};
type Ui = { IconButton?: ComponentType<Record<string, unknown>> };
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

  function GoogleMeetSettings() {
    const [status, setStatus] = React.useState<Status | "loading" | Error>("loading");
    const [clientFile, setClientFile] = React.useState("");
    const [working, setWorking] = React.useState<"auth" | "logout" | null>(null);
    // The last Connect or Disconnect failure, shown in the card.
    const [failure, setFailure] = React.useState<string>();

    const refresh = React.useCallback(async (signal?: AbortSignal) => {
      try {
        setStatus(
          await runCli<Status>(spawn, "status", {
            timeoutMs: STATUS_TIMEOUT_MS,
            ...(signal && { signal }),
          }),
        );
      } catch (error) {
        if (!signal?.aborted) setStatus(error instanceof Error ? error : new Error(String(error)));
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

    const intro = (
      <p>
        Meetings you start from the composer are created in your own Google account, so
        you are the host. Your Google sign-in stays in this computer's keychain, held by
        the <code>buzz-meet</code> command; Buzz never sees it.
      </p>
    );

    if (status === "loading") {
      return <section>{intro}<p>Checking…</p></section>;
    }
    const failureNote = failure && <p role="alert">{failure}</p>;

    if (status instanceof CliUnavailable) {
      return (
        <section>
          {intro}
          <p>{status.message}</p>
          <p>
            Install <code>buzz-meet</code> from{" "}
            <code>github.com/RenatoTadeuFigueiredo/buzz-meet-bot/releases</code>, then reopen this
            page.
          </p>
        </section>
      );
    }
    if (status instanceof Error) {
      return (
        <section>
          {intro}
          <p role="alert">Could not check your Google connection: {status.message}</p>
        </section>
      );
    }
    if (status.connected) {
      return (
        <section>
          {intro}
          <Row>
            <span>Connected as <strong>{status.email ?? "your Google account"}</strong>.</span>
            <button type="button" disabled={working !== null} onClick={() => void disconnect()}>
              {working === "logout" ? "Disconnecting…" : "Disconnect"}
            </button>
          </Row>
          {failureNote}
        </section>
      );
    }
    return (
      <section>
        {intro}
        <p>
          Your organisation's OAuth client file (a Google Cloud <em>Desktop app</em> client,
          usually <code>client_secret_….json</code>):
        </p>
        <Row>
          <input
            type="text"
            aria-label="OAuth client file"
            placeholder="~/Downloads/client_secret_….json"
            value={clientFile}
            onChange={(event) => setClientFile(event.currentTarget.value)}
            style={{ flex: "1 1 16rem", minWidth: 0 }}
          />
          <button type="button" disabled={working !== null} onClick={() => void connect()}>
            {working === "auth" ? "Finish signing in in your browser…" : "Connect Google account"}
          </button>
        </Row>
        {failureNote}
      </section>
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
