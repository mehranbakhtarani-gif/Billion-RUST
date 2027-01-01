export interface KdfDeriveRequest {
  readonly id: number;
  readonly type: "derive";
  readonly password: ArrayBuffer;
  readonly salt: ArrayBuffer;
}

export interface KdfDeriveSuccess {
  readonly id: number;
  readonly ok: true;
  readonly key: CryptoKey;
}

export interface KdfDeriveFailure {
  readonly id: number;
  readonly ok: false;
  readonly error: string;
}

export type KdfWorkerResponse = KdfDeriveSuccess | KdfDeriveFailure;

export function isKdfDeriveRequest(value: unknown): value is KdfDeriveRequest {
  if (typeof value !== "object" || value === null) return false;
  const candidate = value as Record<string, unknown>;
  return Number.isSafeInteger(candidate.id) && (candidate.id as number) > 0 &&
    candidate.type === "derive" &&
    candidate.password instanceof ArrayBuffer && candidate.password.byteLength > 0 &&
    candidate.salt instanceof ArrayBuffer && candidate.salt.byteLength === 16;
}

function isNonExtractableAesGcmKey(value: unknown): value is CryptoKey {
  if (typeof value !== "object" || value === null) return false;
  const key = value as CryptoKey;
  const usages: unknown = key.usages;
  return key.type === "secret" && key.algorithm?.name === "AES-GCM" &&
    key.extractable === false && Array.isArray(usages) &&
    usages.includes("encrypt") && usages.includes("decrypt");
}

export function isKdfWorkerResponse(value: unknown): value is KdfWorkerResponse {
  if (typeof value !== "object" || value === null) return false;
  const candidate = value as Record<string, unknown>;
  if (!Number.isSafeInteger(candidate.id) || (candidate.id as number) <= 0) return false;
  if (candidate.ok === true) return isNonExtractableAesGcmKey(candidate.key);
  return candidate.ok === false && typeof candidate.error === "string";
}
