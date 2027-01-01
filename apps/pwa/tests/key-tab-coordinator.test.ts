import { webcrypto } from "node:crypto";
import { describe, expect, it } from "vitest";
import { WorkspaceKeySession } from "../src/key-session.js";
import {
  WorkspaceKeyTabCoordinator,
  createWorkspaceKeyTabCoordinator,
  type WorkspaceLockChannel
} from "../src/key-tab-coordinator.js";

Object.defineProperty(globalThis, "crypto", { value: webcrypto, configurable: true });

class FakeChannel implements WorkspaceLockChannel {
  onmessage: ((event: MessageEvent) => void) | null = null;
  peer: FakeChannel | undefined;
  closed = false;

  postMessage(message: unknown): void {
    if (this.closed) throw new Error("channel closed");
    this.peer?.onmessage?.({ data: structuredClone(message) } as MessageEvent);
  }

  close(): void {
    this.closed = true;
  }
}

describe("workspace key tab coordination", () => {
  it("propagates lock without transmitting key material", async () => {
    const key = await crypto.subtle.generateKey(
      { name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]
    );
    const firstSession = new WorkspaceKeySession();
    const secondSession = new WorkspaceKeySession();
    firstSession.activate(key);
    secondSession.activate(key);

    const firstChannel = new FakeChannel();
    const secondChannel = new FakeChannel();
    firstChannel.peer = secondChannel;
    secondChannel.peer = firstChannel;

    const first = new WorkspaceKeyTabCoordinator(firstSession, firstChannel);
    const second = new WorkspaceKeyTabCoordinator(secondSession, secondChannel);

    first.lock();
    expect(firstSession.state).toBe("locked");
    expect(secondSession.state).toBe("locked");
    await expect(secondSession.withKey(() => undefined)).rejects.toThrow("locked");

    first.dispose();
    second.dispose();
    expect(firstChannel.closed).toBe(true);
    expect(secondChannel.closed).toBe(true);
  });

  it("ignores malformed and unknown messages", async () => {
    const key = await crypto.subtle.generateKey(
      { name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]
    );
    const session = new WorkspaceKeySession();
    session.activate(key);
    const channel = new FakeChannel();
    new WorkspaceKeyTabCoordinator(session, channel);

    channel.onmessage?.({ data: { version: 1, type: "unlock" } } as MessageEvent);
    channel.onmessage?.({ data: { version: 1, type: "lock", key: "secret" } } as MessageEvent);
    expect(session.state).toBe("unlocked");

    channel.onmessage?.({ data: { version: 1, type: "lock" } } as MessageEvent);
    expect(session.state).toBe("locked");
  });

  it("uses only a validated opaque scope identifier for channel naming", () => {
    const session = new WorkspaceKeySession();
    let channelName = "";
    const channel = new FakeChannel();
    createWorkspaceKeyTabCoordinator(session, "opaque-envelope_123", (name) => {
      channelName = name;
      return channel;
    });
    expect(channelName).toBe("billion-rust:workspace-key:v1:opaque-envelope_123");
    expect(() => createWorkspaceKeyTabCoordinator(session, "tenant@example.com", () => channel))
      .toThrow("opaque workspace channel");
  });

  it("does not allow use after disposal", () => {
    const session = new WorkspaceKeySession();
    const channel = new FakeChannel();
    const coordinator = new WorkspaceKeyTabCoordinator(session, channel);
    coordinator.dispose();
    expect(() => coordinator.lock()).toThrow("disposed");
  });
});
