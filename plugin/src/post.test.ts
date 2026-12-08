import assert from "node:assert/strict";
import { test } from "node:test";
import { postMessage, type Messages } from "./post.ts";

function recorder() {
  const calls: unknown[][] = [];
  const messages: Messages = {
    send: (...args) => calls.push(["send", ...args]),
    reply: (...args) => calls.push(["reply", ...args]),
  };
  return { calls, messages };
}

test("sends to the channel outside a thread", async () => {
  const { calls, messages } = recorder();
  assert.equal(await postMessage(messages, { channelId: "c1" }, "hi"), true);
  assert.deepEqual(calls, [["send", "c1", "hi"]]);
});

test("replies inside a thread", async () => {
  const { calls, messages } = recorder();
  assert.equal(await postMessage(messages, { channelId: "c1", threadRootId: "r1" }, "hi"), true);
  assert.deepEqual(calls, [["reply", "c1", "r1", "hi"]]);
});

test("solo chats get a plain message even with a root", async () => {
  const { calls, messages } = recorder();
  await postMessage(messages, { channelId: "c1", threadRootId: "r1", channelType: "solo" }, "hi");
  assert.deepEqual(calls, [["send", "c1", "hi"]]);
});

test("returns false when the host doesn't let the tool send", async () => {
  assert.equal(await postMessage(undefined, { channelId: "c1" }, "hi"), false);
  assert.equal(await postMessage({}, { channelId: "c1", threadRootId: "r1" }, "hi"), false);
});

test("host errors reach the caller", async () => {
  const messages: Messages = {
    send: () => {
      throw new Error("You can't post here");
    },
  };
  await assert.rejects(postMessage(messages, { channelId: "c1" }, "hi"), /can't post/);
});
