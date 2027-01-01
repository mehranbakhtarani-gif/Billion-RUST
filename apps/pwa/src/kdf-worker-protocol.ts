export interface KdfDeriveRequest {
  readonly id: number;
  readonly type: "derive";
  readonly password: ArrayBuffer;
  readonly salt: ArrayBuffer;
}

export interface KdfDeriveSuccess {
  readonly id: number;
  readonly ok: true;
  readonly key: ArrayBuffer;
}

export interface KdfDeriveFailure {
  readonly id: number;
  readonly ok: false;
  readonly error: string;
}

export type KdfWorkerResponse = KdfDeriveSuccess | KdfDeriveFailure;

export function isKdfWorkerResponse(value: unknown): value is KdfWorkerResponse {
  if (typeof value !== "object" || value === null) return false;
  const candidate = value as Record<string, unknown>;
  if (!Number.isSafeInteger(candidate.id) || (candidate.id as number) <= 0) return false;
  if (candidate.ok === true) return candidate.key instanceof ArrayBuffer && candidate.key.byteLength === 32;
  return candidate.ok === false && typeof candidate.error === "string";
}
