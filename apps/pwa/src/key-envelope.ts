const ENVELOPE_VERSION_V1 = 1 as const;
const ENVELOPE_VERSION_V2 = 2 as const;
const KDF_ID = "argon2id-rust-prototype-v1" as const;
const KDF_MEMORY_KIB = 19 * 1024;
const KDF_ITERATIONS = 2;
const KDF_PARALLELISM = 1;
const SALT_BYTES = 16;
const NONCE_BYTES = 12;
const GENERATION_ID_BYTES = 16;
const NONCE_PREFIX_BYTES = 4;
const TAG_BITS = 128;
const encoder = new TextEncoder();

export interface KeyEnvelopeContext {
  readonly tenantId: string;
  readonly deviceId: string;
  readonly envelopeId: string;
}

export interface KeyGenerationDescriptor {
  /** Lowercase hexadecimal encoding of 128 CSPRNG-generated bits. */
  readonly generationId: string;
  /** Four-byte prefix shared with the IndexedDB nonce namespace. */
  readonly noncePrefix: Uint8Array;
}

interface WrappedDekEnvelopeFields {
  readonly kdf: typeof KDF_ID;
  readonly memoryKiB: typeof KDF_MEMORY_KIB;
  readonly iterations: typeof KDF_ITERATIONS;
  readonly parallelism: typeof KDF_PARALLELISM;
  readonly salt: Uint8Array;
  readonly nonce: Uint8Array;
  readonly ciphertext: ArrayBuffer;
}

export interface WrappedDekEnvelopeV1 extends WrappedDekEnvelopeFields {
  readonly version: typeof ENVELOPE_VERSION_V1;
}

export interface WrappedDekEnvelopeV2 extends WrappedDekEnvelopeFields {
  readonly version: typeof ENVELOPE_VERSION_V2;
  readonly generation: KeyGenerationDescriptor;
}

/** v1 is retained for read-only compatibility; v2 binds a DEK generation to its nonce namespace. */
export type WrappedDekEnvelope = WrappedDekEnvelopeV1 | WrappedDekEnvelopeV2;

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

export function validateKeyGenerationDescriptor(descriptor: KeyGenerationDescriptor): void {
  if (!descriptor || typeof descriptor.generationId !== "string" ||
      !new RegExp("^[0-9a-f]{" + (GENERATION_ID_BYTES * 2) + "}$").test(descriptor.generationId) ||
      !(descriptor.noncePrefix instanceof Uint8Array) ||
      descriptor.noncePrefix.byteLength !== NONCE_PREFIX_BYTES) {
    throw new TypeError("Invalid key-generation descriptor");
  }
}

export function createKeyGenerationDescriptor(
  cryptoProvider: Crypto = globalThis.crypto
): KeyGenerationDescriptor {
  const generationBytes = cryptoProvider.getRandomValues(new Uint8Array(GENERATION_ID_BYTES));
  const noncePrefix = cryptoProvider.getRandomValues(new Uint8Array(NONCE_PREFIX_BYTES));
  const generationId = Array.from(generationBytes)
    .map((part) => part.toString(16).padStart(2, "0"))
    .join("");
  generationBytes.fill(0);
  return { generationId, noncePrefix: Uint8Array.from(noncePrefix) };
}

/** Keep this v1 AAD byte-for-byte stable for existing stored envelopes. */
function aadV1(context: KeyEnvelopeContext): Uint8Array {
  validateContext(context);
  return encoder.encode(JSON.stringify([
    "billion-rust-dek-envelope",
    ENVELOPE_VERSION_V1,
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

function aadV2(
  context: KeyEnvelopeContext,
  generation: KeyGenerationDescriptor
): Uint8Array {
  validateContext(context);
  validateKeyGenerationDescriptor(generation);
  return encoder.encode(JSON.stringify([
    "billion-rust-dek-envelope",
    ENVELOPE_VERSION_V2,
    KDF_ID,
    KDF_MEMORY_KIB,
    KDF_ITERATIONS,
    KDF_PARALLELISM,
    context.tenantId,
    context.deviceId,
    context.envelopeId,
    "dek-wrap",
    generation.generationId,
    Array.from(generation.noncePrefix)
  ]));
}

function envelopeAad(
  context: KeyEnvelopeContext,
  envelope: WrappedDekEnvelope
): Uint8Array {
  return envelope.version === ENVELOPE_VERSION_V1
    ? aadV1(context)
    : aadV2(context, envelope.generation);
}

function assertKek(kek: CryptoKey): void {
  if (kek.type !== "secret" || kek.algorithm.name !== "AES-GCM" ||
      kek.extractable || !kek.usages.includes("encrypt") || !kek.usages.includes("decrypt")) {
    throw new TypeError("A non-extractable AES-GCM KEK is required");
  }
}

export function validateWrappedDekEnvelope(envelope: WrappedDekEnvelope): void {
  const commonValid = envelope &&
    (envelope.version === ENVELOPE_VERSION_V1 || envelope.version === ENVELOPE_VERSION_V2) &&
    envelope.kdf === KDF_ID &&
    envelope.memoryKiB === KDF_MEMORY_KIB &&
    envelope.iterations === KDF_ITERATIONS &&
    envelope.parallelism === KDF_PARALLELISM &&
    envelope.salt instanceof Uint8Array && envelope.salt.byteLength === SALT_BYTES &&
    envelope.nonce instanceof Uint8Array && envelope.nonce.byteLength === NONCE_BYTES &&
    envelope.ciphertext instanceof ArrayBuffer &&
    envelope.ciphertext.byteLength === 32 + TAG_BITS / 8;
  if (!commonValid) throw new Error("Unsupported or malformed DEK envelope");
  if (envelope.version === ENVELOPE_VERSION_V2) {
    validateKeyGenerationDescriptor(envelope.generation);
  }
}

async function createEnvelope(
  kek: CryptoKey,
  context: KeyEnvelopeContext,
  salt: Uint8Array,
  version: typeof ENVELOPE_VERSION_V1 | typeof ENVELOPE_VERSION_V2,
  generation: KeyGenerationDescriptor | undefined,
  cryptoProvider: Crypto
): Promise<CreatedDekEnvelope> {
  assertKek(kek);
  validateContext(context);
  if (!(salt instanceof Uint8Array) || salt.byteLength !== SALT_BYTES) {
    throw new TypeError("A 16-byte KDF salt is required");
  }
  if (version === ENVELOPE_VERSION_V2) {
    if (!generation) throw new TypeError("A key-generation descriptor is required for envelope v2");
    validateKeyGenerationDescriptor(generation);
  }
  const generatedDek = await cryptoProvider.subtle.generateKey(
    { name: "AES-GCM", length: 256 }, true, ["encrypt", "decrypt"]
  );
  const exported = new Uint8Array(await cryptoProvider.subtle.exportKey("raw", generatedDek));
  try {
    const nonce = cryptoProvider.getRandomValues(new Uint8Array(NONCE_BYTES));
    const additionalData = version === ENVELOPE_VERSION_V1
      ? aadV1(context)
      : aadV2(context, generation!);
    const ciphertext = await cryptoProvider.subtle.encrypt(
      { name: "AES-GCM", iv: nonce, additionalData, tagLength: TAG_BITS },
      kek,
      exported
    );
    const key = await cryptoProvider.subtle.importKey(
      "raw", exported, { name: "AES-GCM" }, false, ["encrypt", "decrypt"]
    );
    const common = {
      kdf: KDF_ID,
      memoryKiB: KDF_MEMORY_KIB,
      iterations: KDF_ITERATIONS,
      parallelism: KDF_PARALLELISM,
      salt: Uint8Array.from(salt),
      nonce,
      ciphertext
    };
    const envelope: WrappedDekEnvelope = version === ENVELOPE_VERSION_V1
      ? { version: ENVELOPE_VERSION_V1, ...common }
      : {
          version: ENVELOPE_VERSION_V2,
          ...common,
          generation: {
            generationId: generation!.generationId,
            noncePrefix: Uint8Array.from(generation!.noncePrefix)
          }
        };
    return { key, envelope };
  } finally {
    exported.fill(0);
  }
}

/** Creates a legacy v1 envelope. New generation-aware workspaces should use createWrappedDekV2. */
export function createWrappedDek(
  kek: CryptoKey,
  context: KeyEnvelopeContext,
  salt: Uint8Array,
  cryptoProvider: Crypto = globalThis.crypto
): Promise<CreatedDekEnvelope> {
  return createEnvelope(kek, context, salt, ENVELOPE_VERSION_V1, undefined, cryptoProvider);
}

export function createWrappedDekV2(
  kek: CryptoKey,
  context: KeyEnvelopeContext,
  salt: Uint8Array,
  generation: KeyGenerationDescriptor,
  cryptoProvider: Crypto = globalThis.crypto
): Promise<CreatedDekEnvelope> {
  return createEnvelope(kek, context, salt, ENVELOPE_VERSION_V2, generation, cryptoProvider);
}

export async function unwrapDek(
  kek: CryptoKey,
  context: KeyEnvelopeContext,
  envelope: WrappedDekEnvelope,
  cryptoProvider: Crypto = globalThis.crypto
): Promise<CryptoKey> {
  assertKek(kek);
  validateWrappedDekEnvelope(envelope);
  let rawDek: Uint8Array | undefined;
  try {
    const plaintext = await cryptoProvider.subtle.decrypt(
      {
        name: "AES-GCM",
        iv: envelope.nonce,
        additionalData: envelopeAad(context, envelope),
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

/**
 * Rewraps the same DEK under a new KEK. For v2, the immutable generation
 * descriptor is preserved and authenticated again; nonce state is untouched.
 */
export async function rewrapWrappedDek(
  oldKek: CryptoKey,
  newKek: CryptoKey,
  context: KeyEnvelopeContext,
  envelope: WrappedDekEnvelope,
  newSalt: Uint8Array,
  cryptoProvider: Crypto = globalThis.crypto
): Promise<WrappedDekEnvelope> {
  assertKek(oldKek);
  assertKek(newKek);
  validateWrappedDekEnvelope(envelope);
  if (!(newSalt instanceof Uint8Array) || newSalt.byteLength !== SALT_BYTES ||
      newSalt.every((value, index) => value === envelope.salt[index])) {
    throw new TypeError("A fresh 16-byte KDF salt is required");
  }

  let rawDek: Uint8Array | undefined;
  try {
    const plaintext = await cryptoProvider.subtle.decrypt(
      {
        name: "AES-GCM",
        iv: envelope.nonce,
        additionalData: envelopeAad(context, envelope),
        tagLength: TAG_BITS
      },
      oldKek,
      envelope.ciphertext
    );
    rawDek = new Uint8Array(plaintext);
    if (rawDek.byteLength !== 32) throw new Error("Invalid DEK length");

    let nonce = cryptoProvider.getRandomValues(new Uint8Array(NONCE_BYTES));
    while (nonce.every((value, index) => value === envelope.nonce[index])) {
      nonce = cryptoProvider.getRandomValues(new Uint8Array(NONCE_BYTES));
    }
    const ciphertext = await cryptoProvider.subtle.encrypt(
      {
        name: "AES-GCM",
        iv: nonce,
        additionalData: envelopeAad(context, envelope),
        tagLength: TAG_BITS
      },
      newKek,
      rawDek
    );
    return {
      ...envelope,
      salt: Uint8Array.from(newSalt),
      nonce,
      ciphertext,
      ...(envelope.version === ENVELOPE_VERSION_V2
        ? { generation: { generationId: envelope.generation.generationId,
            noncePrefix: Uint8Array.from(envelope.generation.noncePrefix) } }
        : {})
    } as WrappedDekEnvelope;
  } catch {
    throw new Error("DEK rewrap authentication failed");
  } finally {
    rawDek?.fill(0);
  }
}
