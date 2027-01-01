import type { WorkspaceKeySession } from "./key-session.js";

const MESSAGE_VERSION = 1 as const;
const LOCK_MESSAGE = Object.freeze({ version: MESSAGE_VERSION, type: "lock" });

export interface WorkspaceLockChannel {
  onmessage: ((event: MessageEvent) => void) | null;
  postMessage(message: unknown): void;
  close(): void;
}

function isLockMessage(value: unknown): boolean {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
  const message = value as Record<string, unknown>;
  return message.version === MESSAGE_VERSION && message.type === "lock" &&
    Object.keys(message).length === 2;
}

/**
 * Propagates lock-only notifications. No key material or identity metadata is
 * sent through BroadcastChannel. Any same-origin sender can cause a safe lock.
 */
export class WorkspaceKeyTabCoordinator {
  private disposed = false;
  private readonly handleMessage = (event: MessageEvent): void => {
    if (!this.disposed && isLockMessage(event.data)) {
      this.session.lock();
      this.onRemoteLock();
    }
  };

  constructor(
    private readonly session: WorkspaceKeySession,
    private readonly channel: WorkspaceLockChannel,
    private readonly onRemoteLock: () => void = () => {}
  ) {
    this.channel.onmessage = this.handleMessage;
  }

  lock(): void {
    if (this.disposed) throw new Error("Workspace key tab coordinator is disposed");
    this.session.lock();
    this.channel.postMessage(LOCK_MESSAGE);
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    if (this.channel.onmessage === this.handleMessage) {
      this.channel.onmessage = null;
    }
    this.channel.close();
  }
}

export function createWorkspaceKeyTabCoordinator(
  session: WorkspaceKeySession,
  opaqueScopeId: string,
  channelFactory: (name: string) => WorkspaceLockChannel =
    (name) => new BroadcastChannel(name),
  onRemoteLock: () => void = () => {}
): WorkspaceKeyTabCoordinator {
  if (typeof opaqueScopeId !== "string" ||
      !/^[A-Za-z0-9_-]{1,128}$/.test(opaqueScopeId)) {
    throw new TypeError("An opaque workspace channel identifier is required");
  }
  return new WorkspaceKeyTabCoordinator(
    session,
    channelFactory(`billion-rust:workspace-key:v1:${opaqueScopeId}`),
    onRemoteLock
  );
}
