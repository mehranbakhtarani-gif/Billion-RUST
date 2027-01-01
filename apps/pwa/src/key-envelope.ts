const ENVELOPE_VERSION = 1 as const;
const KDF_ID = "argon2id-rust-prototype-v1" as const;
const KDF_MEMORY_KIB = 19 * 1024;
const KDF_ITERATIONS = 2;
const KDF_PARALLELISM = 1;
const SALT_BYTES = 16;
const NONCE_BYTES = 12;
const TAG_BITS = 128;
const encoder = new TextEncoder();

export interface KeyEnvelopeContext {
  readonly tenantId: string;
  readonly deviceId: string;
  readonly envelopeId: string;
}

export interface WrappedDekEnvelope {
  readonly version: typeof ENVELOPE_VERSION;
  readonly kdf: typeof KDF_ID;
  readonly memoryKiB: typeof KDF_MEMORY_KIB;
  readonly iterations: typeof KDF_ITERATIONS;
  readonly parallelism: typeof KDF_PARALLELISM;
  readonly salt: Uint8Array;
  readonly nonce: Uint8Array;
  readonly ciphertext: ArrayBuffer;
}

export interface CreatedDekEnvelope {
  readonly key: CryptoKey;
  readonly envelope: WrappedDekEnvelope;
}

function validateContext(context: KeyEnvelopeContext): void {
  for (const field of ["tenantId", "deviceId", "envelopeId"] as const) {
    if (typeof context[field] !== "string" || context[field].length === 0 || context[field].length > 256) {
      throw new TypeError("Invalid key-envelope context");
    }
  }
}

function aad(context: KeyEnvelopeContext): Uint8Array {
  validateContext(context);
  return encoder.encode(JSON.stringify([
    "billion-rust-dek-envelope",
    ENVELOPE_VERSION,
    KDF_ID,
    KDF_MEMORY_KIB,
    KDF_ITERATIONS,
    KDF_PARALLELISM,
    context.tenantId,
    context.deviceId,
    context.envelopeId,
    "dek-wrap"
  ]));
}

function assertKek(kek: CryptoKey): void {
  if (kek.type !== "secret" || kek.algorithm.name !== "AES-GCM" ||
      kek.extractable || !kek.usages.includes("encrypt") || !kek.usages.includes("decrypt")) {
    throw new TypeError("A non-extractable AES-GCM KEK is required");
  }
}

function validateEnvelope(envelope: WrappedDekEnvelope): void {
  if (envelope.version !== ENVELOPE_VERSION || envelope.kdf !== KDF_ID ||
      envelope.memoryKiB !== KDF_MEMORY_KIB || envelope.iterations !== KDF_ITERATIONS ||
      envelope.parallelism !== KDF_PARALLELISM ||
      !(envelope.salt instanceof Uint8Array) || envelope.salt.byteLength !== SALT_BYTES ||
      !(envelope.nonce instanceof Uint8Array) || envelope.nonce.byteLength !== NONCE_BYTES ||
      !(envelope.ciphertext instanceof ArrayBuffer) || envelope.ciphertext.byteLength !== 32 + TAG_BITS / 8) {
    throw new Error("Unsupported or malformed DEK envelope");
  }
}

export async function createWrappedDek(
  kek: CryptoKey,
  context: KeyEnvelopeContext,
  salt: Uint8Array,
  cryptoProvider: Crypto = globalThis.crypto
): Promise<CreatedDekEnvelope> {
  assertKek(kek);
  if (!(salt instanceof Uint8Array) || salt.byteLength !== SALT_BYTES) {
    throw new TypeError("A 16-byte KDF salt is required");
  }
  const rawDek = new Uint8Array(32);
  try {
    cryptoProvider.getRandomValues(rawDek);
    const extractableDek = await cryptoProvider.subtle.importKey(
      "raw", rawDek, { name: "AES-GCM" }, true, ["encrypt", "decrypt"]
    );
    const exported = new Uint8Array(await cryptoProvider.subtle.exportKey("raw", extractableDek));
    try {
      const nonce = cryptoProvider.getRandomValues(new Uint8Array(NONCE_BYTES));
      const ciphertext = await cryptoProvider.subtle.encrypt(
        { name: "AES-GCM", iv: nonce, additionalData: aad(context), tagLength: TAG_BITS },
        kek,
        exported
      );
      const key = await cryptoProvider.subtle.importKey(
        "raw", exported, { name: "AES-GCM" }, false, ["encrypt", "decrypt"]
      );
      return {
        key,
        envelope: {
          version: ENVELOPE_VERSION,
          kdf: KDF_ID,
          memoryKiB: KDF_MEMORY_KIB,
          iterations: KDF_ITERATIONS,
          parallelism: KDF_PARALLELISM,
          salt: Uint8Array.from(salt),
          nonce,
          ciphertext
        }
      };
    } finally {
      exported.fill(0);
    }
  } finally {
    rawDek.fill(0);
  }
}

export async function unwrapDek(
  kek: CryptoKey,
  context: KeyEnvelopeContext,
  envelope: WrappedDekEnvelope,
  cryptoProvider: Crypto = globalThis.crypto
): Promise<CryptoKey> {
  assertKek(kek);
  validateEnvelope(envelope);
  let rawDek: Uint8Array | undefined;
  try {
    const plaintext = await cryptoProvider.subtle.decrypt(
      {
        name: "AES-GCM",
        iv: envelope.nonce,
        additionalData: aad(context),
        tagLength: TAG_BITS
      },
      kek,
      envelope.ciphertext
    );
    rawDek = new Uint8Array(plaintext);
    if (rawDek.byteLength !== 32) throw new Error("Invalid DEK length");
    return await cryptoProvider.subtle.importKey(
      "raw", rawDek, { name: "AES-GCM" }, false, ["encrypt", "decrypt"]
    );
  } catch {
    throw new Error("DEK envelope authentication failed");
  } finally {
    rawDek?.fill(0);
  }
}
