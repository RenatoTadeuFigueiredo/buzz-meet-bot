// src/cli.ts
/** `buzz-meet` cannot run here: no desktop, or it isn't installed. */
var CliUnavailable = class extends Error {};
/** `buzz-meet` ran and reported a failure. */
var CliError = class extends Error {
	/** The CLI's category, such as `auth_error` or `network_error`. */
	category;
	retryable;
	constructor(message, category, retryable) {
		super(message);
		this.category = category;
		this.retryable = retryable;
	}
	/** No Google account is connected, or its sign-in expired. */
	get needsSignIn() {
		return this.category === "auth_error";
	}
};
/** The `buzz-meet settings` flag that sets each one. */
var SETTING_FLAGS = {
	transcription: "transcribe",
	smartNotes: "notes",
	recording: "record"
};
/** Check `settings`' answer before it reaches the card. */
function parseDefaults(value) {
	const defaults = value;
	if (!defaults || typeof defaults.transcription !== "boolean" || typeof defaults.smartNotes !== "boolean" || typeof defaults.recording !== "boolean") throw new CliError("buzz-meet returned unexpected settings.", "error", false);
	return defaults;
}
var MEET_URL = /^https:\/\/meet\.google\.com\/[a-z]{3}-[a-z]{4}-[a-z]{3}$/;
/** Turn one finished run into its JSON answer, or throw what went wrong. */
function parseOutput(output) {
	if (output.code === 0) try {
		return JSON.parse(output.stdout);
	} catch {
		throw new CliError("buzz-meet printed something that is not JSON.", "error", false);
	}
	const line = output.stderr.trim().split("\n").at(-1) ?? "";
	let reported;
	try {
		reported = JSON.parse(line);
	} catch {}
	if (reported && typeof reported.message === "string") fail(reported.message, typeof reported.error === "string" ? reported.error : "error", reported.retryable === true);
	return fail(`buzz-meet failed: ${(output.stderr.trim() || `exit code ${output.code ?? "signal"}`).slice(0, 300)}`, "error", false);
}
function fail(message, category, retryable) {
	throw new CliError(message, category, retryable);
}
/** Check `create`'s answer before any of it reaches a draft. */
function parseMeeting(value) {
	const meeting = value;
	if (!meeting || meeting.type !== "buzz.meet/v1" || typeof meeting.meetingUri !== "string" || !MEET_URL.test(meeting.meetingUri)) throw new CliError("buzz-meet returned an unexpected meeting.", "error", false);
	return meeting;
}
/** The text put in the draft: the plain link, so every client can use it. */
function draftText(meeting) {
	return `Google Meet: ${meeting.meetingUri}`;
}
/** Whether `url` is a Google Meet room link, such as meet.google.com/abc-defg-hij. */
function isMeetLink(url) {
	return MEET_URL.test(url.replace(/[?#].*$/, ""));
}
/** The room code of a Meet link, such as `abc-defg-hij`. */
function meetCode(url) {
	return url.replace(/[?#].*$/, "").split("/").pop() ?? "";
}
/** Runs one declared `buzz-meet` process to its end and returns its JSON. */
async function runCli(spawn, id, { args = [], timeoutMs, signal }) {
	if (!spawn) throw new CliUnavailable("Meet Links needs the Buzz desktop app.");
	signal?.throwIfAborted();
	let stdout = "";
	let stderr = "";
	let process;
	try {
		process = await spawn(id, {
			args,
			onStdout: (data) => {
				stdout += data;
			},
			onStderr: (data) => {
				stderr += data;
			}
		});
	} catch (error) {
		throw new CliUnavailable(`buzz-meet could not start (${error instanceof Error ? error.message : String(error)}). Is it installed and on your PATH?`);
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
		return parseOutput({
			stdout,
			stderr,
			code
		});
	} finally {
		abort.removeEventListener("abort", stop);
	}
}
// src/post.ts
/**
* Sends `content` to `to`. Returns false when this host doesn't let the tool
* send, so the caller can put the text in the draft instead. Errors from the
* host are thrown.
*/
async function postMessage(messages, to, content) {
	if (to.threadRootId && to.channelType !== "solo") {
		if (typeof messages?.reply !== "function") return false;
		await messages.reply(to.channelId, to.threadRootId, content);
		return true;
	}
	if (typeof messages?.send !== "function") return false;
	await messages.send(to.channelId, content);
	return true;
}
// src/index.tsx
var inject = [
	"react",
	"conversation",
	"settingsCards",
	"host"
];
var SETTINGS_ID = "account";
var CREATE_TIMEOUT_MS = 45e3;
var STATUS_TIMEOUT_MS = 1e4;
var KEYCHAIN_TIMEOUT_MS = 9e4;
var KEYCHAIN_HINT_AFTER_MS = 2e3;
var AUTH_TIMEOUT_MS = 33e4;
function apply(ctx) {
	const React = ctx.react;
	const host = ctx.host;
	const spawn = host.spawn?.bind(host);
	const notices = ctx.reflect.get("notices");
	const ui = ctx.reflect.get("ui");
	/** Shows a notice; false on hosts without the optional `notices` service,
	* so the caller can show the message itself. */
	function tell(title, description) {
		if (!notices) return false;
		notices.show({
			title,
			...description && { description }
		});
		return true;
	}
	/** A notice for `error`; `failed` titles anything that isn't a known case. */
	function explain(error, failed = "Could not create the meeting") {
		if (error instanceof CliUnavailable) return {
			title: "Install buzz-meet to start meetings",
			description: `${error.message} Get it from github.com/RenatoTadeuFigueiredo/buzz-meet-bot/releases.`
		};
		if (error instanceof CliError && error.needsSignIn) return {
			title: "Connect your Google account",
			description: "Open Settings → Meet Links and choose Connect Google account."
		};
		if (error instanceof DOMException && error.name === "TimeoutError") return {
			title: "Google Meet took too long",
			description: "Try again."
		};
		return {
			title: failed,
			description: error instanceof Error ? error.message : String(error)
		};
	}
	function VideoIcon() {
		return /* @__PURE__ */ React.createElement("svg", {
			width: "16",
			height: "16",
			viewBox: "0 0 24 24",
			"aria-hidden": "true",
			fill: "none",
			stroke: "currentColor",
			strokeWidth: "2",
			strokeLinecap: "round",
			strokeLinejoin: "round"
		}, /* @__PURE__ */ React.createElement("rect", {
			x: "2",
			y: "6",
			width: "14",
			height: "12",
			rx: "2"
		}), /* @__PURE__ */ React.createElement("path", { d: "M16 10l6-3v10l-6-3z" }));
	}
	function MeetTool({ disabled, insertText, focus, session, channelId, threadRootId }) {
		const [busy, setBusy] = React.useState(false);
		const [problem, setProblem] = React.useState();
		const label = busy ? "Creating Google Meet…" : problem ?? "Start a Google Meet and send the link";
		async function start() {
			setBusy(true);
			setProblem(void 0);
			try {
				const meeting = parseMeeting(await runCli(spawn, "create", { timeoutMs: CREATE_TIMEOUT_MS }));
				const text = draftText(meeting);
				if (meeting.notice && !tell("Google Meet", meeting.notice)) setProblem(meeting.notice);
				const to = {
					channelId,
					threadRootId,
					channelType: session.channels.get?.(channelId)?.channelType
				};
				let sent = false;
				try {
					sent = await postMessage(session.messages, to, text);
				} catch {}
				if (sent) return;
				if (insertText(text)) {
					focus();
					return;
				}
				await host.writeClipboardText?.(meeting.meetingUri);
				if (!tell("Meeting created", `${meeting.meetingUri} (copied to the clipboard)`)) setProblem(`Meeting created and copied: ${meeting.meetingUri}`);
			} catch (error) {
				const { title, description } = explain(error);
				if (!tell(title, description)) setProblem(`${title}: ${description}`);
			} finally {
				setBusy(false);
			}
		}
		const props = {
			type: "button",
			"aria-label": label,
			title: label,
			"aria-busy": busy,
			disabled: disabled || busy,
			onClick: () => void start()
		};
		const IconButton = ui?.IconButton;
		return IconButton ? /* @__PURE__ */ React.createElement(IconButton, {
			size: "sm",
			icon: /* @__PURE__ */ React.createElement(VideoIcon, null),
			...props
		}) : /* @__PURE__ */ React.createElement("button", {
			...props,
			style: {
				display: "inline-grid",
				placeItems: "center",
				width: "2rem",
				height: "2rem",
				padding: 0,
				border: "none",
				borderRadius: "999px",
				background: "transparent",
				color: "inherit"
			}
		}, /* @__PURE__ */ React.createElement(VideoIcon, null));
	}
	ctx.conversation.registerTool({
		id: "start",
		title: "Meet Links",
		order: 20,
		component: MeetTool
	});
	function Row({ children }) {
		return /* @__PURE__ */ React.createElement("div", { style: {
			display: "flex",
			flexWrap: "wrap",
			gap: "var(--space-2)",
			alignItems: "center"
		} }, children);
	}
	const MUTED = { color: "color-mix(in srgb, currentColor 65%, transparent)" };
	const STACK = {
		display: "flex",
		flexDirection: "column",
		gap: "var(--space-2)"
	};
	/** A group of settings rows, divided the way the host's own settings are. */
	function Group({ children }) {
		const SettingsGroup = ui?.SettingsGroup;
		return SettingsGroup ? /* @__PURE__ */ React.createElement(SettingsGroup, null, children) : /* @__PURE__ */ React.createElement("div", { style: STACK }, children);
	}
	function Action({ children, onClick, disabled, loading, variant = "subtle" }) {
		const Button = ui?.Button;
		return Button ? /* @__PURE__ */ React.createElement(Button, {
			variant,
			size: "sm",
			disabled,
			loading,
			onClick
		}, children) : /* @__PURE__ */ React.createElement("button", {
			type: "button",
			disabled: disabled || loading,
			onClick
		}, children);
	}
	/** One row: a title, a line under it, and a control or value at the end. */
	function InfoRow({ title, subtitle, trailing }) {
		const PreferenceRow = ui?.PreferenceRow;
		if (PreferenceRow) return /* @__PURE__ */ React.createElement(PreferenceRow, {
			title,
			subtitle,
			trailing
		});
		return /* @__PURE__ */ React.createElement("div", { style: {
			display: "flex",
			gap: "var(--space-2)",
			alignItems: "center"
		} }, /* @__PURE__ */ React.createElement("div", { style: {
			flex: "1 1 auto",
			minWidth: 0
		} }, /* @__PURE__ */ React.createElement("div", null, title), subtitle && /* @__PURE__ */ React.createElement("div", { style: MUTED }, subtitle)), trailing);
	}
	function Toggle({ label, description, checked, disabled, onChange }) {
		const SwitchPreferenceRow = ui?.SwitchPreferenceRow;
		if (SwitchPreferenceRow) return /* @__PURE__ */ React.createElement(SwitchPreferenceRow, {
			label,
			description,
			checked,
			disabled,
			onCheckedChange: onChange
		});
		return /* @__PURE__ */ React.createElement(InfoRow, {
			title: label,
			subtitle: description,
			trailing: /* @__PURE__ */ React.createElement("input", {
				type: "checkbox",
				"aria-label": label,
				checked,
				disabled,
				onChange: (event) => onChange(event.currentTarget.checked)
			})
		});
	}
	const OPTION_ROWS = [
		[
			"transcription",
			"Transcript",
			"What was said, as a document in your Google Drive."
		],
		[
			"smartNotes",
			"Notes by Gemini",
			"A summary with next steps, written by Gemini."
		],
		[
			"recording",
			"Video recording",
			"A video of the call, saved to your Google Drive."
		]
	];
	/** What the person's new meetings start automatically. */
	function MeetingOptions() {
		const [options, setOptions] = React.useState();
		const [problem, setProblem] = React.useState();
		const [saving, setSaving] = React.useState(false);
		/** Runs `buzz-meet settings` and shows its answer; false when it failed. */
		const run = React.useCallback(async (args, signal) => {
			try {
				const answer = await runCli(spawn, "settings", {
					args,
					timeoutMs: STATUS_TIMEOUT_MS,
					...signal && { signal }
				});
				setOptions(parseDefaults(answer));
				setProblem(void 0);
				return true;
			} catch (error) {
				if (signal?.aborted) return false;
				setProblem({
					text: explain(error, "buzz-meet failed").description,
					outdated: error instanceof CliError && error.category === "user_error"
				});
				return false;
			}
		}, []);
		React.useEffect(() => {
			const controller = new AbortController();
			run([], controller.signal);
			return () => controller.abort();
		}, [run]);
		async function set(key, on) {
			const before = options;
			setOptions((current) => current && {
				...current,
				[key]: on
			});
			setSaving(true);
			if (!await run([`--${SETTING_FLAGS[key]}`, on ? "on" : "off"])) setOptions(before);
			setSaving(false);
		}
		if (!options) {
			if (!problem) return null;
			if (problem.outdated) return /* @__PURE__ */ React.createElement("p", { role: "alert" }, "Update ", /* @__PURE__ */ React.createElement("code", null, "buzz-meet"), " to choose what your meetings start automatically.");
			return /* @__PURE__ */ React.createElement(Group, null, /* @__PURE__ */ React.createElement(InfoRow, {
				title: "Could not read your meeting options",
				subtitle: problem.text,
				trailing: /* @__PURE__ */ React.createElement(Action, { onClick: () => void run([]) }, "Try again")
			}));
		}
		return /* @__PURE__ */ React.createElement("div", { style: STACK }, /* @__PURE__ */ React.createElement("h3", { style: { margin: 0 } }, "When a meeting starts"), /* @__PURE__ */ React.createElement(Group, null, OPTION_ROWS.map(([key, label, description]) => /* @__PURE__ */ React.createElement(Toggle, {
			key,
			label,
			description,
			checked: options[key],
			disabled: saving,
			onChange: (on) => void set(key, on)
		}))), /* @__PURE__ */ React.createElement("p", { style: {
			...MUTED,
			margin: 0
		} }, "Google Meet starts these automatically and tells everyone in the call. Your choice applies to meetings you start from now on. These features need a Google Workspace plan that includes them."), problem && /* @__PURE__ */ React.createElement("p", { role: "alert" }, "Not saved: ", problem.text));
	}
	/** The card's frame: what the plugin does, then its rows. */
	function Card({ children }) {
		return /* @__PURE__ */ React.createElement("section", { style: {
			...STACK,
			gap: "var(--space-panel-inset)"
		} }, /* @__PURE__ */ React.createElement("p", { style: {
			...MUTED,
			margin: 0
		} }, "Start a Google Meet from the composer. Meetings are created in your own Google account, so you are the host. Your sign-in stays in this computer's keychain; Buzz never sees it."), children);
	}
	function GoogleMeetSettings() {
		const [status, setStatus] = React.useState("loading");
		const [slow, setSlow] = React.useState(false);
		const [clientFile, setClientFile] = React.useState("");
		const [working, setWorking] = React.useState(null);
		const [failure, setFailure] = React.useState();
		const refresh = React.useCallback(async (signal) => {
			const hint = setTimeout(() => setSlow(true), KEYCHAIN_HINT_AFTER_MS);
			try {
				setStatus(await runCli(spawn, "status", {
					timeoutMs: KEYCHAIN_TIMEOUT_MS,
					...signal && { signal }
				}));
			} catch (error) {
				if (!signal?.aborted) setStatus(error instanceof Error ? error : new Error(String(error)));
			} finally {
				clearTimeout(hint);
				setSlow(false);
			}
		}, []);
		React.useEffect(() => {
			const controller = new AbortController();
			refresh(controller.signal);
			return () => controller.abort();
		}, [refresh]);
		async function connect() {
			setWorking("auth");
			setFailure(void 0);
			try {
				const path = clientFile.trim();
				await runCli(spawn, "auth", {
					args: path ? [`--client-file=${path}`] : [],
					timeoutMs: AUTH_TIMEOUT_MS
				});
			} catch (error) {
				const { title, description } = explain(error, "Could not connect Google");
				setFailure(`${error instanceof CliError && error.needsSignIn ? "Sign-in failed" : title}: ${description}`);
			} finally {
				setWorking(null);
				refresh();
			}
		}
		async function disconnect() {
			setWorking("logout");
			setFailure(void 0);
			try {
				await runCli(spawn, "logout", { timeoutMs: STATUS_TIMEOUT_MS * 3 });
			} catch (error) {
				const { title, description } = explain(error, "Could not disconnect");
				setFailure(`${title}: ${description}`);
			} finally {
				setWorking(null);
				refresh();
			}
		}
		const failureNote = failure && /* @__PURE__ */ React.createElement("p", { role: "alert" }, failure);
		if (status === "loading") return /* @__PURE__ */ React.createElement(Card, null, /* @__PURE__ */ React.createElement(Group, null, /* @__PURE__ */ React.createElement(InfoRow, {
			title: "Google account",
			subtitle: slow ? "If macOS asks for your keychain password, enter it and choose Always Allow." : "Checking…"
		})));
		if (status instanceof CliUnavailable) return /* @__PURE__ */ React.createElement(Card, null, /* @__PURE__ */ React.createElement(Group, null, /* @__PURE__ */ React.createElement(InfoRow, {
			title: "buzz-meet is not installed",
			subtitle: /* @__PURE__ */ React.createElement(React.Fragment, null, status.message, " Install it from", " ", /* @__PURE__ */ React.createElement("code", null, "github.com/RenatoTadeuFigueiredo/buzz-meet-bot/releases"), ", then reopen this page.")
		})));
		if (status instanceof Error) return /* @__PURE__ */ React.createElement(Card, null, /* @__PURE__ */ React.createElement(Group, null, /* @__PURE__ */ React.createElement(InfoRow, {
			title: "Could not check your Google connection",
			subtitle: status.message,
			trailing: /* @__PURE__ */ React.createElement(Action, { onClick: () => {
				setStatus("loading");
				refresh();
			} }, "Try again")
		})));
		if (status.connected) return /* @__PURE__ */ React.createElement(Card, null, /* @__PURE__ */ React.createElement(Group, null, /* @__PURE__ */ React.createElement(InfoRow, {
			title: "Google account",
			subtitle: status.email ?? "Connected",
			trailing: /* @__PURE__ */ React.createElement(Action, {
				disabled: working !== null,
				loading: working === "logout",
				onClick: () => void disconnect()
			}, "Disconnect")
		})), failureNote, /* @__PURE__ */ React.createElement(MeetingOptions, null));
		const Field = ui?.Field;
		const Input = ui?.Input;
		const fileLabel = "OAuth client file";
		const fileHelp = "Your organisation's Google Cloud Desktop app client, usually client_secret_….json.";
		const filePlaceholder = "~/Downloads/client_secret_….json";
		return /* @__PURE__ */ React.createElement(Card, null, /* @__PURE__ */ React.createElement("h3", { style: { margin: 0 } }, "Connect your Google account"), Field && Input ? /* @__PURE__ */ React.createElement(Field, {
			label: fileLabel,
			description: fileHelp
		}, /* @__PURE__ */ React.createElement(Input, {
			value: clientFile,
			placeholder: filePlaceholder,
			onValueChange: (value) => setClientFile(value)
		})) : /* @__PURE__ */ React.createElement("label", { style: STACK }, /* @__PURE__ */ React.createElement("span", null, fileLabel), /* @__PURE__ */ React.createElement("input", {
			type: "text",
			placeholder: filePlaceholder,
			value: clientFile,
			onChange: (event) => setClientFile(event.currentTarget.value)
		}), /* @__PURE__ */ React.createElement("span", { style: MUTED }, fileHelp)), /* @__PURE__ */ React.createElement("div", null, /* @__PURE__ */ React.createElement(Action, {
			variant: "prominent",
			disabled: working !== null,
			loading: working === "auth",
			onClick: () => void connect()
		}, working === "auth" ? "Finish signing in in your browser…" : "Connect Google account")), failureNote);
	}
	ctx.settingsCards.register({
		id: SETTINGS_ID,
		title: "Meet Links",
		component: GoogleMeetSettings
	});
	const conversation = ctx.conversation;
	if (typeof conversation.registerLinkPreview === "function") conversation.registerLinkPreview({
		id: "join",
		title: "Meet Links",
		matches: isMeetLink,
		component: ({ url, open }) => /* @__PURE__ */ React.createElement("a", {
			className: "ui-card",
			href: url,
			target: "_blank",
			rel: "noopener noreferrer",
			"aria-label": `Join Google Meet ${meetCode(url)}`,
			onClick: (event) => {
				if (!event.metaKey && !event.ctrlKey && !event.shiftKey && !event.altKey && open()) event.preventDefault();
			},
			style: {
				display: "block",
				padding: "var(--space-2) var(--space-panel-inset)",
				color: "inherit",
				textDecoration: "none"
			}
		}, /* @__PURE__ */ React.createElement(Row, null, /* @__PURE__ */ React.createElement(VideoIcon, null), /* @__PURE__ */ React.createElement("span", { style: { flex: "1 1 auto" } }, /* @__PURE__ */ React.createElement("strong", null, "Google Meet"), " · ", meetCode(url)), /* @__PURE__ */ React.createElement("span", {
			"aria-hidden": "true",
			style: {
				padding: "0.35rem 0.9rem",
				borderRadius: "999px",
				border: "1px solid color-mix(in srgb, currentColor 25%, transparent)"
			}
		}, "Join")))
	});
}
export { apply, inject };
