const ENVELOPE_VERSION = 1 as const;
const GCM_NONCE_BYTES = 12;
const GCM_TAG_BITS = 128;
const encoder = new TextEncoder();

export interface RecordContext {
  readonly tenantId: string;
  readonly deviceId: string;
  readonly recordId: string;
  readonly schemaVersion: number;
  readonly purpose: string;
}

export interface EncryptedRecord {
  readonly version: typeof ENVELOPE_VERSION;
  readonly nonce: Uint8Array;
  readonly ciphertext: ArrayBuffer;
}

function validateContext(context: RecordContext): void {
  for (const name of ["tenantId", "deviceId", "recordId", "purpose"] as const) {
    if (typeof context[name] !== "string" || context[name].length === 0) {
      throw new TypeError("Invalid encryption context: " + name);
    }
  }
  if (!Number.isSafeInteger(context.schemaVersion) || context.schemaVersion <= 0) {
    throw new TypeError("schemaVersion must be a positive safe integer");
  }
}

function additionalData(context: RecordContext): Uint8Array {
  validateContext(context);
  return encoder.encode(JSON.stringify([
    ENVELOPE_VERSION,
    context.tenantId,
    context.deviceId,
    context.recordId,
    context.schemaVersion,
    context.purpose
  ]));
}

function assertKey(key: CryptoKey): void {
  if (key.type !== "secret" || key.algorithm.name !== "AES-GCM" ||
      key.extractable || !key.usages.includes("encrypt") || !key.usages.includes("decrypt")) {
    throw new TypeError("A non-extractable AES-GCM key with encrypt/decrypt usages is required");
  }
}

export async function createAesGcmKey(
  cryptoProvider: Crypto = globalThis.crypto
): Promise<CryptoKey> {
  if (!cryptoProvider?.subtle) throw new Error("WebCrypto is unavailable");
  return cryptoProvider.subtle.generateKey(
    { name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]
  );
}

export async function encryptRecord(
  key: CryptoKey,
  context: RecordContext,
  plaintext: Uint8Array,
  cryptoProvider: Crypto = globalThis.crypto
): Promise<EncryptedRecord> {
  assertKey(key);
  if (!(plaintext instanceof Uint8Array)) throw new TypeError("plaintext must be Uint8Array");
  const nonce = cryptoProvider.getRandomValues(new Uint8Array(GCM_NONCE_BYTES));
  const ciphertext = await cryptoProvider.subtle.encrypt(
    { name: "AES-GCM", iv: nonce, additionalData: additionalData(context), tagLength: GCM_TAG_BITS },
    key,
    plaintext
  );
  return { version: ENVELOPE_VERSION, nonce, ciphertext };
}

export async function decryptRecord(
  key: CryptoKey,
  context: RecordContext,
  envelope: EncryptedRecord,
  cryptoProvider: Crypto = globalThis.crypto
): Promise<Uint8Array> {
  assertKey(key);
  if (envelope.version !== ENVELOPE_VERSION || envelope.nonce.byteLength !== GCM_NONCE_BYTES) {
    throw new Error("Unsupported or malformed encrypted record");
  }
  try {
    const plaintext = await cryptoProvider.subtle.decrypt(
      { name: "AES-GCM", iv: envelope.nonce, additionalData: additionalData(context), tagLength: GCM_TAG_BITS },
      key,
      envelope.ciphertext
    );
    return new Uint8Array(plaintext);
  } catch {
    throw new Error("Encrypted record authentication failed");
  }
}
