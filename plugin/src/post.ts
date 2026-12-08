// Sends the meeting link as the person's own message, the way Buzz's GitHub
// plugin sends a "Resolve" request: a reply inside a thread, otherwise a
// message in the channel. Solo chats have no threads, so they always get a
// plain message.

/** The part of the composer session this needs. */
export type Messages = {
  send?(channelId: string, content: string): unknown;
  reply?(channelId: string, rootId: string, content: string): unknown;
};

/** What the composer tells a tool about where it is. */
export type Destination = {
  channelId: string;
  threadRootId?: string | undefined;
  channelType?: string | undefined;
};

/**
 * Sends `content` to `to`. Returns false when this host doesn't let the tool
 * send, so the caller can put the text in the draft instead. Errors from the
 * host are thrown.
 */
export async function postMessage(
  messages: Messages | undefined,
  to: Destination,
  content: string,
): Promise<boolean> {
  if (to.threadRootId && to.channelType !== "solo") {
    if (typeof messages?.reply !== "function") return false;
    await messages.reply(to.channelId, to.threadRootId, content);
    return true;
  }
  if (typeof messages?.send !== "function") return false;
  await messages.send(to.channelId, content);
  return true;
}
