use crate::prelude::*;
use crate::remote::config::*;
use std::fmt;

use aes_gcm::{
    aead::{Aead, Payload},
    Aes256Gcm, KeyInit, Nonce,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use p256::{
    ecdh::diffie_hellman,
    ecdsa::{
        signature::{Signer, Verifier},
        Signature, SigningKey, VerifyingKey,
    },
    elliptic_curve::{sec1::ToSec1Point, zeroize::Zeroize, Generate},
    PublicKey, SecretKey,
};
use rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

type HmacSha256 = Hmac<Sha256>;

pub(crate) const PAIRING_TTL_SECONDS: u64 = 300;
pub(crate) const PROTOCOL_VERSION: u32 = 1;

const PROTO_NS: &str = "operon";
const RELAY_GATE_PREFIX: &[u8] = concat!("operon", "-relay-gate-v1:").as_bytes();
const RELAY_CLIENT_PREFIX: &[u8] = concat!("operon", "-relay-client-v1:").as_bytes();
const E2EE_TRANSCRIPT_PREFIX: &[u8] = concat!("operon", "-e2ee-v1\0").as_bytes();
const CLIENT_FINISH_PREFIX: &[u8] = concat!("operon", "-client-finish-v1\0").as_bytes();
const PAIR_PROOF_PREFIX: &[u8] = concat!("operon", "-pair-proof-v1\0").as_bytes();
const HKDF_INFO_H2C: &[u8] = concat!("operon", "-h2c-v1").as_bytes();
const HKDF_INFO_C2H: &[u8] = concat!("operon", "-c2h-v1").as_bytes();
const HKDF_INFO_RESUME: &[u8] = concat!("operon", "-resume-v1").as_bytes();
const RESUME_MIX_PREFIX: &[u8] = concat!("operon", "-resume-mix-v1\0").as_bytes();

pub(crate) fn encode_b64url(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub(crate) fn decode_b64url(raw: &str) -> Result<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(raw)
        .map_err(|error| anyhow!("invalid base64url: {error}"))
}

pub(crate) fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub(crate) fn sha256_bytes(parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

pub(crate) fn sha256_parts_hex(parts: &[&[u8]]) -> String {
    hex_encode(&sha256_bytes(parts))
}

impl HostIdentity {
    pub(crate) fn generate() -> Self {
        let mut channel_bytes = [0u8; 32];
        let mut token_bytes = [0u8; 32];
        OsRng.fill_bytes(&mut channel_bytes);
        OsRng.fill_bytes(&mut token_bytes);
        let signing_key = SigningKey::generate();
        let pub_bytes = signing_key
            .verifying_key()
            .to_sec1_point(false)
            .as_bytes()
            .to_vec();
        Self {
            host_id: Uuid::new_v4(),
            channel_id: hex_encode(&channel_bytes),
            host_token: hex_encode(&token_bytes),
            signing_key_b64: encode_b64url(&signing_key.to_bytes()),
            public_key_b64: encode_b64url(&pub_bytes),
        }
    }

    pub(crate) fn signing_key(&self) -> Result<SigningKey> {
        let mut raw = decode_b64url(&self.signing_key_b64)?;
        let res = SigningKey::from_slice(&raw)
            .map_err(|error| anyhow!("invalid host signing key: {error}"));
        raw.zeroize();
        res
    }

    pub(crate) fn public_key_bytes(&self) -> Result<Vec<u8>> {
        let raw = decode_b64url(&self.public_key_b64)?;
        if raw.len() != 65 || raw[0] != 0x04 {
            return Err(anyhow!("host public key must be 65-byte uncompressed SEC1"));
        }
        Ok(raw)
    }
}

#[derive(Clone)]
pub(crate) struct PairingOffer {
    pub(crate) pairing_code: [u8; 32],
    pub(crate) expires_at: u64,
    pub(crate) consumed: bool,
}

impl fmt::Debug for PairingOffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PairingOffer")
            .field("pairing_code", &"[REDACTED]")
            .field("expires_at", &self.expires_at)
            .field("consumed", &self.consumed)
            .finish()
    }
}

impl Drop for PairingOffer {
    fn drop(&mut self) {
        self.pairing_code.zeroize();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct PairingPayload {
    pub(crate) v: u32,
    pub(crate) relay: String,
    pub(crate) ch: String,
    pub(crate) hp: String,
    pub(crate) pc: String,
    pub(crate) hn: String,
}

impl PairingOffer {
    pub(crate) fn new(now_secs: u64) -> Self {
        let mut pairing_code = [0u8; 32];
        OsRng.fill_bytes(&mut pairing_code);
        Self {
            pairing_code,
            expires_at: now_secs.saturating_add(PAIRING_TTL_SECONDS),
            consumed: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn from_code(pairing_code: [u8; 32], now_secs: u64) -> Self {
        Self {
            pairing_code,
            expires_at: now_secs.saturating_add(PAIRING_TTL_SECONDS),
            consumed: false,
        }
    }

    pub(crate) fn is_active(&self, now_secs: u64) -> bool {
        !self.consumed && now_secs <= self.expires_at
    }

    pub(crate) fn consume(&mut self) -> bool {
        if self.consumed {
            return false;
        }
        self.consumed = true;
        self.pairing_code.zeroize();
        true
    }

    pub(crate) fn pairing_gate_hash(&self) -> String {
        sha256_parts_hex(&[RELAY_GATE_PREFIX, &self.pairing_code])
    }

    pub(crate) fn pairing_uri(
        &self,
        relay_url: &str,
        channel_id: &str,
        host_pub_b64: &str,
        host_name: &str,
    ) -> Result<String> {
        let clean_relay = validate_relay_url(relay_url)?;
        if !is_hex_64(channel_id) {
            return Err(anyhow!("invalid channel_id"));
        }
        let payload = PairingPayload {
            v: PROTOCOL_VERSION,
            relay: clean_relay.clone(),
            ch: channel_id.to_owned(),
            hp: host_pub_b64.to_owned(),
            pc: encode_b64url(&self.pairing_code),
            hn: host_name.to_owned(),
        };
        let encoded = encode_b64url(serde_json::to_string(&payload)?.as_bytes());
        // Keep secrets strictly in URL fragment (#pair=) so HTTP requests, proxy
        // logs, and Referer headers never carry pairing_code or host_pub.
        Ok(format!("{clean_relay}/#pair={encoded}"))
    }
}

#[cfg(test)]
pub(crate) fn parse_pairing_uri(uri: &str) -> Result<PairingPayload> {
    let (_, fragment) = uri
        .split_once('#')
        .ok_or_else(|| anyhow!("pairing URI missing #pair= fragment"))?;
    let encoded = fragment
        .strip_prefix("pair=")
        .ok_or_else(|| anyhow!("pairing URI fragment must start with pair="))?;
    let json_bytes = decode_b64url(encoded)?;
    let payload: PairingPayload = serde_json::from_slice(&json_bytes)?;
    if payload.v != PROTOCOL_VERSION {
        return Err(anyhow!("unsupported protocol version {}", payload.v));
    }
    validate_relay_url(&payload.relay)?;
    if !is_hex_64(&payload.ch) {
        return Err(anyhow!("invalid channel id in pairing URI"));
    }
    Ok(payload)
}

pub(crate) fn client_allow_hash(client_pub65: &[u8]) -> String {
    sha256_parts_hex(&[RELAY_CLIENT_PREFIX, client_pub65])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HandshakeMode {
    Pair,
    Session,
}

impl HandshakeMode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Pair => "pair",
            Self::Session => "session",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ClientHelloMsg {
    #[serde(rename = "type")]
    pub(crate) msg_type: String,
    pub(crate) v: u32,
    pub(crate) client_id: Uuid,
    pub(crate) client_pub: String,
    pub(crate) client_eph_pub: String,
    pub(crate) client_nonce: String,
    pub(crate) mode: HandshakeMode,
    #[serde(default)]
    pub(crate) device_name: Option<String>,
    /// Pair: this client can keep a resume secret. Session: it holds one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) resume: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ServerHelloMsg {
    #[serde(rename = "type")]
    pub(crate) msg_type: String,
    pub(crate) host_eph_pub: String,
    pub(crate) host_nonce: String,
    pub(crate) host_sig: String,
    /// Pair only: the host keeps the resume secret the client offered to keep.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) resume: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ClientFinishPayload {
    pub(crate) client_sig: String,
    #[serde(default)]
    pub(crate) pair_proof: Option<String>,
    #[serde(default)]
    pub(crate) device_name: Option<String>,
    /// Pair only: whether the client saw the host agree. Neither hello flag is
    /// signed, so this encrypted copy is what shows that a relay changed one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) resume: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct EncryptedEnvelope {
    #[serde(rename = "type")]
    pub(crate) msg_type: String,
    pub(crate) seq: u64,
    pub(crate) ct: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    HostToClient,
    ClientToHost,
}

impl Direction {
    fn tag_byte(self) -> u8 {
        match self {
            Self::HostToClient => 0x01,
            Self::ClientToHost => 0x02,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::HostToClient => "h2c",
            Self::ClientToHost => "c2h",
        }
    }
}

pub(crate) struct TranscriptInputs<'a> {
    pub(crate) channel_id: &'a str,
    pub(crate) host_pub65: &'a [u8],
    pub(crate) client_id: Uuid,
    pub(crate) client_pub65: &'a [u8],
    pub(crate) client_eph_pub65: &'a [u8],
    pub(crate) client_nonce32: &'a [u8],
    pub(crate) host_eph_pub65: &'a [u8],
    pub(crate) host_nonce32: &'a [u8],
    pub(crate) mode: HandshakeMode,
}

pub(crate) fn compute_transcript_t1(inputs: &TranscriptInputs<'_>) -> [u8; 32] {
    let client_id_str = inputs.client_id.to_string();
    sha256_bytes(&[
        E2EE_TRANSCRIPT_PREFIX,
        inputs.channel_id.as_bytes(),
        b"\0",
        inputs.host_pub65,
        client_id_str.as_bytes(),
        b"\0",
        inputs.client_pub65,
        inputs.client_eph_pub65,
        inputs.client_nonce32,
        inputs.host_eph_pub65,
        inputs.host_nonce32,
        inputs.mode.as_str().as_bytes(),
    ])
}

pub(crate) fn compute_client_finish_message(t1: &[u8; 32]) -> [u8; 32] {
    sha256_bytes(&[CLIENT_FINISH_PREFIX, t1])
}

pub(crate) fn compute_pair_proof(pairing_code: &[u8; 32], t1: &[u8; 32]) -> Result<[u8; 32]> {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(pairing_code)
        .map_err(|_| anyhow!("invalid HMAC key length"))?;
    mac.update(PAIR_PROOF_PREFIX);
    mac.update(t1);
    Ok(mac.finalize().into_bytes().into())
}

/// The secret both sides keep from a pairing. It depends on the pairing code,
/// which only the QR code carries, so a recorded reconnect stays closed even to
/// someone who later breaks the P-256 exchange (change 459).
pub(crate) fn derive_resume_secret(
    t1: &[u8; 32],
    shared_secret32: &[u8],
    pairing_code: &[u8; 32],
) -> Result<[u8; 32]> {
    let mut ikm = Vec::with_capacity(shared_secret32.len() + 32);
    ikm.extend_from_slice(shared_secret32);
    ikm.extend_from_slice(pairing_code);
    let hk = Hkdf::<Sha256>::new(Some(t1), &ikm);
    ikm.zeroize();
    let mut secret = [0u8; 32];
    hk.expand(HKDF_INFO_RESUME, &mut secret)
        .map_err(|_| anyhow!("hkdf expand resume failed"))?;
    Ok(secret)
}

/// What the resume secret adds to one session's keys. A MAC rather than the
/// secret itself, so a browser can hold the secret as a key it cannot export.
pub(crate) fn compute_resume_mix(resume_secret: &[u8; 32], t1: &[u8; 32]) -> Result<[u8; 32]> {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(resume_secret)
        .map_err(|_| anyhow!("invalid HMAC key length"))?;
    mac.update(RESUME_MIX_PREFIX);
    mac.update(t1);
    Ok(mac.finalize().into_bytes().into())
}

/// `mixed_in` is the pairing code when pairing, and the resume mix when a
/// session has one.
pub(crate) fn derive_session_keys(
    t1: &[u8; 32],
    shared_secret32: &[u8],
    mixed_in: Option<&[u8; 32]>,
) -> Result<([u8; 32], [u8; 32])> {
    let mut ikm = Vec::with_capacity(shared_secret32.len() + 32);
    ikm.extend_from_slice(shared_secret32);
    if let Some(secret) = mixed_in {
        ikm.extend_from_slice(secret);
    }
    let hk = Hkdf::<Sha256>::new(Some(t1), &ikm);
    let mut k_h2c = [0u8; 32];
    let mut k_c2h = [0u8; 32];
    hk.expand(HKDF_INFO_H2C, &mut k_h2c)
        .map_err(|_| anyhow!("hkdf expand h2c failed"))?;
    hk.expand(HKDF_INFO_C2H, &mut k_c2h)
        .map_err(|_| anyhow!("hkdf expand c2h failed"))?;
    ikm.zeroize();
    Ok((k_h2c, k_c2h))
}

fn build_nonce(dir: Direction, seq: u64) -> [u8; 12] {
    let mut nonce = [0u8; 12];
    nonce[0] = dir.tag_byte();
    nonce[4..12].copy_from_slice(&seq.to_be_bytes());
    nonce
}

fn build_aad(channel_id: &str, dir: Direction, seq: u64) -> String {
    format!("{PROTO_NS}-v1:{}:{channel_id}:{seq}", dir.label())
}

fn decode_p256_public_key_65(b64: &str) -> Result<(PublicKey, Vec<u8>)> {
    let bytes = decode_b64url(b64)?;
    if bytes.len() != 65 || bytes[0] != 0x04 {
        return Err(anyhow!(
            "P-256 public key must be 65-byte uncompressed SEC1"
        ));
    }
    let pk = PublicKey::from_sec1_bytes(&bytes)
        .map_err(|error| anyhow!("invalid P-256 public key: {error}"))?;
    Ok((pk, bytes))
}

fn decode_nonce_32(b64: &str) -> Result<[u8; 32]> {
    let bytes = decode_b64url(b64)?;
    bytes
        .try_into()
        .map_err(|_| anyhow!("nonce must be 32 bytes"))
}

pub(crate) struct E2eeSession {
    channel_id: String,
    tx_key: [u8; 32],
    rx_key: [u8; 32],
    tx_cipher: Aes256Gcm,
    rx_cipher: Aes256Gcm,
    tx_dir: Direction,
    rx_dir: Direction,
    tx_seq: u64,
    next_rx_seq: u64,
}

impl Drop for E2eeSession {
    fn drop(&mut self) {
        self.tx_key.zeroize();
        self.rx_key.zeroize();
    }
}

impl E2eeSession {
    fn build_cipher(key: &[u8; 32]) -> Aes256Gcm {
        Aes256Gcm::new_from_slice(key).expect("32-byte key is valid for AES-256-GCM")
    }

    pub(crate) fn new_host(
        channel_id: String,
        k_h2c: [u8; 32],
        k_c2h: [u8; 32],
        next_rx_seq: u64,
    ) -> Self {
        let tx_cipher = Self::build_cipher(&k_h2c);
        let rx_cipher = Self::build_cipher(&k_c2h);
        Self {
            channel_id,
            tx_key: k_h2c,
            rx_key: k_c2h,
            tx_cipher,
            rx_cipher,
            tx_dir: Direction::HostToClient,
            rx_dir: Direction::ClientToHost,
            tx_seq: 0,
            next_rx_seq,
        }
    }

    #[cfg(test)]
    pub(crate) fn new_client(
        channel_id: String,
        k_h2c: [u8; 32],
        k_c2h: [u8; 32],
        tx_seq: u64,
    ) -> Self {
        let tx_cipher = Self::build_cipher(&k_c2h);
        let rx_cipher = Self::build_cipher(&k_h2c);
        Self {
            channel_id,
            tx_key: k_c2h,
            rx_key: k_h2c,
            tx_cipher,
            rx_cipher,
            tx_dir: Direction::ClientToHost,
            rx_dir: Direction::HostToClient,
            tx_seq,
            next_rx_seq: 0,
        }
    }

    #[cfg(test)]
    pub(crate) fn key_bytes_are_zero(&self) -> bool {
        self.tx_key.iter().all(|&b| b == 0) && self.rx_key.iter().all(|&b| b == 0)
    }

    pub(crate) fn encrypt_bytes(&mut self, plaintext: &[u8]) -> Result<EncryptedEnvelope> {
        let seq = self.tx_seq;
        let nonce_bytes = build_nonce(self.tx_dir, seq);
        let aad = build_aad(&self.channel_id, self.tx_dir, seq);
        let ct = self
            .tx_cipher
            .encrypt(
                &Nonce::from(nonce_bytes),
                Payload {
                    msg: plaintext,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| anyhow!("AES-GCM encryption failed"))?;
        self.tx_seq = self
            .tx_seq
            .checked_add(1)
            .ok_or_else(|| anyhow!("sequence overflow"))?;
        Ok(EncryptedEnvelope {
            msg_type: "enc".to_owned(),
            seq,
            ct: encode_b64url(&ct),
        })
    }

    pub(crate) fn encrypt_json<T: Serialize>(&mut self, payload: &T) -> Result<EncryptedEnvelope> {
        let plaintext = serde_json::to_vec(payload)?;
        self.encrypt_bytes(&plaintext)
    }

    pub(crate) fn decrypt_bytes(&mut self, env: &EncryptedEnvelope) -> Result<Vec<u8>> {
        if env.msg_type != "enc" {
            return Err(anyhow!("unexpected envelope type"));
        }
        if env.seq < self.next_rx_seq {
            return Err(anyhow!(
                "replay or out-of-order frame: got seq {} < expected >= {}",
                env.seq,
                self.next_rx_seq
            ));
        }
        let ct = decode_b64url(&env.ct)?;
        let nonce_bytes = build_nonce(self.rx_dir, env.seq);
        let aad = build_aad(&self.channel_id, self.rx_dir, env.seq);
        let plaintext = self
            .rx_cipher
            .decrypt(
                &Nonce::from(nonce_bytes),
                Payload {
                    msg: &ct,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| anyhow!("AES-GCM authentication failed"))?;
        self.next_rx_seq = env
            .seq
            .checked_add(1)
            .ok_or_else(|| anyhow!("sequence overflow"))?;
        Ok(plaintext)
    }

    #[cfg(test)]
    pub(crate) fn decrypt_json<T: for<'de> Deserialize<'de>>(
        &mut self,
        env: &EncryptedEnvelope,
    ) -> Result<T> {
        let plaintext = self.decrypt_bytes(env)?;
        serde_json::from_slice(&plaintext).map_err(Into::into)
    }
}

pub(crate) struct PendingHostHandshake {
    pub(crate) mode: HandshakeMode,
    pub(crate) client_id: Uuid,
    pub(crate) client_pub_b64: String,
    pub(crate) client_pub65: Vec<u8>,
    pub(crate) device_name: String,
    t1: [u8; 32],
    pairing_code: Option<[u8; 32]>,
    /// Pair only, and only for a client that offered to keep it.
    resume_secret: Option<[u8; 32]>,
    session: Option<E2eeSession>,
}

impl Drop for PendingHostHandshake {
    fn drop(&mut self) {
        self.t1.zeroize();
        if let Some(code) = &mut self.pairing_code {
            code.zeroize();
        }
        if let Some(secret) = &mut self.resume_secret {
            secret.zeroize();
        }
    }
}

impl PendingHostHandshake {
    pub(crate) fn pairing_code(&self) -> Option<&[u8; 32]> {
        self.pairing_code.as_ref()
    }

    pub(crate) fn resume_secret(&self) -> Option<&[u8; 32]> {
        self.resume_secret.as_ref()
    }

    pub(crate) fn accept_client_hello(
        identity: &HostIdentity,
        hello: &ClientHelloMsg,
        paired_devices: &[PairedDevice],
        active_offer: Option<&PairingOffer>,
        now_secs: u64,
    ) -> Result<(ServerHelloMsg, Self)> {
        let eph_secret = SecretKey::generate();
        let mut host_nonce = [0u8; 32];
        OsRng.fill_bytes(&mut host_nonce);
        Self::accept_client_hello_with_ephemeral(
            identity,
            hello,
            paired_devices,
            active_offer,
            now_secs,
            &eph_secret,
            host_nonce,
        )
    }

    pub(crate) fn accept_client_hello_with_ephemeral(
        identity: &HostIdentity,
        hello: &ClientHelloMsg,
        paired_devices: &[PairedDevice],
        active_offer: Option<&PairingOffer>,
        now_secs: u64,
        host_eph_secret: &SecretKey,
        host_nonce: [u8; 32],
    ) -> Result<(ServerHelloMsg, Self)> {
        if hello.msg_type != "hello" || hello.v != PROTOCOL_VERSION {
            return Err(anyhow!("unsupported client hello"));
        }
        let (_, client_pub65) = decode_p256_public_key_65(&hello.client_pub)?;
        let (client_eph_pub, client_eph_pub65) = decode_p256_public_key_65(&hello.client_eph_pub)?;
        let client_nonce = decode_nonce_32(&hello.client_nonce)?;

        let (pairing_code, mut known_resume_secret) = match hello.mode {
            HandshakeMode::Pair => {
                let offer = active_offer
                    .filter(|o| o.is_active(now_secs))
                    .ok_or_else(|| anyhow!("no active pairing offer"))?;
                (Some(offer.pairing_code), None)
            }
            HandshakeMode::Session => {
                let known = paired_devices
                    .iter()
                    .find(|d| d.client_id == hello.client_id)
                    .ok_or_else(|| anyhow!("unknown client_id"))?;
                if known.revoked {
                    return Err(anyhow!("client device is revoked"));
                }
                if known.public_key_b64 != hello.client_pub {
                    return Err(anyhow!("client public key mismatch"));
                }
                // Never fall back: a relay that drops the flag would otherwise
                // choose the weaker keys for both sides.
                match (&known.resume_secret, hello.resume) {
                    (Some(secret), true) => (None, Some(secret.to_bytes()?)),
                    (None, false) => (None, None),
                    (Some(_), false) => {
                        return Err(anyhow!("client did not use its resume secret"));
                    }
                    (None, true) => {
                        return Err(anyhow!("no resume secret for this client; pair again"));
                    }
                }
            }
        };

        let host_pub65 = identity.public_key_bytes()?;
        let host_sign_key = identity.signing_key()?;
        let host_eph_pub65 = host_eph_secret
            .public_key()
            .to_sec1_point(false)
            .as_bytes()
            .to_vec();

        let t1 = compute_transcript_t1(&TranscriptInputs {
            channel_id: &identity.channel_id,
            host_pub65: &host_pub65,
            client_id: hello.client_id,
            client_pub65: &client_pub65,
            client_eph_pub65: &client_eph_pub65,
            client_nonce32: &client_nonce,
            host_eph_pub65: &host_eph_pub65,
            host_nonce32: &host_nonce,
            mode: hello.mode,
        });
        let host_sig: Signature = host_sign_key.sign(&t1);
        let shared = diffie_hellman(
            host_eph_secret.to_nonzero_scalar(),
            client_eph_pub.as_affine(),
        );
        let shared_bytes = shared.raw_secret_bytes();
        let mut resume_mix = known_resume_secret
            .as_ref()
            .map(|secret| compute_resume_mix(secret, &t1))
            .transpose()?;
        known_resume_secret.zeroize();
        let (mut k_h2c, mut k_c2h) = derive_session_keys(
            &t1,
            &shared_bytes[..],
            pairing_code.as_ref().or(resume_mix.as_ref()),
        )?;
        resume_mix.zeroize();
        let resume_secret = pairing_code
            .as_ref()
            .filter(|_| hello.resume)
            .map(|code| derive_resume_secret(&t1, &shared_bytes[..], code))
            .transpose()?;

        let device_name = hello
            .device_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Mobile Device")
            .chars()
            .take(64)
            .collect();

        let server_hello = ServerHelloMsg {
            msg_type: "server_hello".to_owned(),
            host_eph_pub: encode_b64url(&host_eph_pub65),
            host_nonce: encode_b64url(&host_nonce),
            host_sig: encode_b64url(&host_sig.to_bytes()),
            resume: resume_secret.is_some(),
        };
        let session = E2eeSession::new_host(identity.channel_id.clone(), k_h2c, k_c2h, 0);
        k_h2c.zeroize();
        k_c2h.zeroize();
        let pending = Self {
            mode: hello.mode,
            client_id: hello.client_id,
            client_pub_b64: hello.client_pub.clone(),
            client_pub65,
            device_name,
            t1,
            pairing_code,
            resume_secret,
            session: Some(session),
        };
        Ok((server_hello, pending))
    }

    pub(crate) fn finish(mut self, env: &EncryptedEnvelope) -> Result<(E2eeSession, String)> {
        if env.seq != 0 {
            return Err(anyhow!("client finish must use seq 0"));
        }
        let mut session = self
            .session
            .take()
            .ok_or_else(|| anyhow!("missing handshake session"))?;
        let plaintext = session.decrypt_bytes(env)?;
        let finish: ClientFinishPayload = serde_json::from_slice(&plaintext)?;
        let client_vk = VerifyingKey::from_sec1_bytes(&self.client_pub65)
            .map_err(|error| anyhow!("invalid client verifying key: {error}"))?;
        let sig_bytes = decode_b64url(&finish.client_sig)?;
        let client_sig = Signature::from_slice(&sig_bytes)
            .map_err(|error| anyhow!("invalid client signature: {error}"))?;
        let finish_msg = compute_client_finish_message(&self.t1);
        client_vk
            .verify(&finish_msg, &client_sig)
            .map_err(|_| anyhow!("client signature verification failed"))?;

        if self.mode == HandshakeMode::Pair {
            let code = self
                .pairing_code
                .ok_or_else(|| anyhow!("missing pairing code"))?;
            let proof_b64 = finish
                .pair_proof
                .as_deref()
                .ok_or_else(|| anyhow!("missing pair_proof in pair mode"))?;
            let proof_bytes = decode_b64url(proof_b64)?;
            let expected = compute_pair_proof(&code, &self.t1)?;
            if proof_bytes.len() != 32 || !bool::from(expected.ct_eq(&proof_bytes)) {
                return Err(anyhow!("invalid pair_proof"));
            }
            if finish.resume != self.resume_secret.is_some().then_some(true) {
                return Err(anyhow!("resume offer was changed on the way"));
            }
        }

        let name = finish
            .device_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(64).collect())
            .unwrap_or_else(|| std::mem::take(&mut self.device_name));
        Ok((session, name))
    }
}

/// Client-side handshake state used by unit and loopback E2E tests.
#[cfg(test)]
pub(crate) struct ClientHandshake {
    channel_id: String,
    host_pub65: Vec<u8>,
    client_id: Uuid,
    client_sign_key: SigningKey,
    client_eph_secret: SecretKey,
    client_nonce: [u8; 32],
    mode: HandshakeMode,
    pairing_code: Option<[u8; 32]>,
    device_name: String,
    /// What this client does about the resume secret: a client from before
    /// change 459 says nothing.
    resume: ClientResume,
}

#[cfg(test)]
#[derive(Clone, Copy)]
pub(crate) enum ClientResume {
    Silent,
    Offer,
    Hold([u8; 32]),
}

#[cfg(test)]
impl ClientHandshake {
    /// Joins change 459: offers to keep a secret when pairing, uses the held
    /// one in a session.
    pub(crate) fn with_resume(
        (mut hello, mut state): (ClientHelloMsg, Self),
        resume: ClientResume,
    ) -> (ClientHelloMsg, Self) {
        hello.resume = !matches!(resume, ClientResume::Silent);
        state.resume = resume;
        (hello, state)
    }

    pub(crate) fn start(
        channel_id: String,
        host_pub65: Vec<u8>,
        client_id: Uuid,
        client_sign_key: SigningKey,
        mode: HandshakeMode,
        pairing_code: Option<[u8; 32]>,
        device_name: String,
    ) -> (ClientHelloMsg, Self) {
        let client_eph_secret = SecretKey::generate();
        let mut client_nonce = [0u8; 32];
        OsRng.fill_bytes(&mut client_nonce);
        Self::start_with_ephemeral(
            channel_id,
            host_pub65,
            client_id,
            client_sign_key,
            mode,
            pairing_code,
            device_name,
            client_eph_secret,
            client_nonce,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start_with_ephemeral(
        channel_id: String,
        host_pub65: Vec<u8>,
        client_id: Uuid,
        client_sign_key: SigningKey,
        mode: HandshakeMode,
        pairing_code: Option<[u8; 32]>,
        device_name: String,
        client_eph_secret: SecretKey,
        client_nonce: [u8; 32],
    ) -> (ClientHelloMsg, Self) {
        let client_pub65 = client_sign_key
            .verifying_key()
            .to_sec1_point(false)
            .as_bytes()
            .to_vec();
        let client_eph_pub65 = client_eph_secret
            .public_key()
            .to_sec1_point(false)
            .as_bytes()
            .to_vec();
        let hello = ClientHelloMsg {
            msg_type: "hello".to_owned(),
            v: PROTOCOL_VERSION,
            client_id,
            client_pub: encode_b64url(&client_pub65),
            client_eph_pub: encode_b64url(&client_eph_pub65),
            client_nonce: encode_b64url(&client_nonce),
            mode,
            device_name: Some(device_name.clone()),
            resume: false,
        };
        let state = Self {
            channel_id,
            host_pub65,
            client_id,
            client_sign_key,
            client_eph_secret,
            client_nonce,
            mode,
            pairing_code,
            device_name,
            resume: ClientResume::Silent,
        };
        (hello, state)
    }

    pub(crate) fn finish(
        &self,
        server_hello: &ServerHelloMsg,
    ) -> Result<(EncryptedEnvelope, E2eeSession)> {
        let (env, session, _) = self.finish_keeping_resume(server_hello)?;
        Ok((env, session))
    }

    pub(crate) fn finish_keeping_resume(
        &self,
        server_hello: &ServerHelloMsg,
    ) -> Result<(EncryptedEnvelope, E2eeSession, Option<[u8; 32]>)> {
        if server_hello.msg_type != "server_hello" {
            return Err(anyhow!("unexpected server_hello message type"));
        }
        let (host_eph_pub, host_eph_pub65) = decode_p256_public_key_65(&server_hello.host_eph_pub)?;
        let host_nonce = decode_nonce_32(&server_hello.host_nonce)?;
        let host_sig_bytes = decode_b64url(&server_hello.host_sig)?;
        let host_sig = Signature::from_slice(&host_sig_bytes)
            .map_err(|error| anyhow!("invalid host signature: {error}"))?;

        let client_pub65 = self
            .client_sign_key
            .verifying_key()
            .to_sec1_point(false)
            .as_bytes()
            .to_vec();
        let client_eph_pub65 = self
            .client_eph_secret
            .public_key()
            .to_sec1_point(false)
            .as_bytes()
            .to_vec();

        let t1 = compute_transcript_t1(&TranscriptInputs {
            channel_id: &self.channel_id,
            host_pub65: &self.host_pub65,
            client_id: self.client_id,
            client_pub65: &client_pub65,
            client_eph_pub65: &client_eph_pub65,
            client_nonce32: &self.client_nonce,
            host_eph_pub65: &host_eph_pub65,
            host_nonce32: &host_nonce,
            mode: self.mode,
        });

        let host_vk = VerifyingKey::from_sec1_bytes(&self.host_pub65)
            .map_err(|error| anyhow!("invalid host verifying key: {error}"))?;
        host_vk
            .verify(&t1, &host_sig)
            .map_err(|_| anyhow!("host signature verification failed"))?;

        let shared = diffie_hellman(
            self.client_eph_secret.to_nonzero_scalar(),
            host_eph_pub.as_affine(),
        );
        let shared_bytes = shared.raw_secret_bytes();
        let resume_mix = match self.resume {
            ClientResume::Hold(secret) => Some(compute_resume_mix(&secret, &t1)?),
            ClientResume::Silent | ClientResume::Offer => None,
        };
        let (k_h2c, k_c2h) = derive_session_keys(
            &t1,
            &shared_bytes[..],
            self.pairing_code.as_ref().or(resume_mix.as_ref()),
        )?;
        let offered = matches!(self.resume, ClientResume::Offer);
        let resume_secret = self
            .pairing_code
            .as_ref()
            .filter(|_| offered && server_hello.resume)
            .map(|code| derive_resume_secret(&t1, &shared_bytes[..], code))
            .transpose()?;

        let mut session = E2eeSession::new_client(self.channel_id.clone(), k_h2c, k_c2h, 0);
        let finish_msg = compute_client_finish_message(&t1);
        let client_sig: Signature = self.client_sign_key.sign(&finish_msg);
        let pair_proof = match (self.mode, self.pairing_code.as_ref()) {
            (HandshakeMode::Pair, Some(code)) => {
                Some(encode_b64url(&compute_pair_proof(code, &t1)?))
            }
            _ => None,
        };
        let payload = ClientFinishPayload {
            client_sig: encode_b64url(&client_sig.to_bytes()),
            pair_proof,
            device_name: Some(self.device_name.clone()),
            resume: offered.then_some(resume_secret.is_some()),
        };
        let finish_env = session.encrypt_json(&payload)?;
        Ok((finish_env, session, resume_secret))
    }
}
