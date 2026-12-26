//! Wire compatibility with Herdr Kit mobile v2 (d0c9d8e, mobile/secure.js).
//! RustCrypto owns key agreement, derivation and authenticated encryption.
//! The SSH relay gets a routing identifier, never the invitation or chat data.
use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::Aead};
use anyhow::{Result, anyhow, ensure};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use p256::{PublicKey, SecretKey, elliptic_curve::sec1::ToSec1Point};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub(super) fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| anyhow!("random source unavailable"))?;
    Ok(bytes)
}

pub(super) fn route(kind: &str, value: &str) -> String {
    format!("{:x}", Sha256::digest(format!("herdr-kit/{kind}/{value}")))
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Hello {
    pub key: String,
    nonce: String,
}

pub(super) struct Identity(SecretKey);

impl Identity {
    pub fn create() -> Result<Self> {
        Ok(Self(
            SecretKey::from_slice(&random::<32>()?).map_err(|_| anyhow!("identity unavailable"))?,
        ))
    }
    pub fn saved(&self) -> String {
        B64.encode(self.0.to_bytes())
    }
    pub fn load(saved: &str) -> Result<Self> {
        Ok(Self(
            SecretKey::from_slice(&B64.decode(saved)?).map_err(|_| anyhow!("invalid identity"))?,
        ))
    }
    pub fn public(&self) -> String {
        B64.encode(self.0.public_key().to_sec1_point(false).as_bytes())
    }
    pub fn hello(&self) -> Result<Hello> {
        Ok(Hello {
            key: self.public(),
            nonce: B64.encode(random::<32>()?),
        })
    }
    pub fn connect(
        &self,
        computer: &Hello,
        phone: &Hello,
        origin: &str,
        code: &str,
    ) -> Result<Session> {
        ensure!(
            phone.key.len() == 88
                && phone.nonce.len() == 44
                && B64.decode(&phone.nonce)?.len() == 32,
            "invalid hello"
        );
        let peer = PublicKey::from_sec1_bytes(&B64.decode(&phone.key)?)
            .map_err(|_| anyhow!("invalid peer"))?;
        ensure!(
            B64.encode(peer.to_sec1_point(false).as_bytes()) == phone.key,
            "invalid peer"
        );
        let shared = p256::ecdh::diffie_hellman(self.0.to_nonzero_scalar(), peer.as_affine());
        let salt = Sha256::digest(format!("{}{}", computer.nonce, phone.nonce));
        let base = hkdf::Hkdf::<Sha256>::new(Some(&salt), shared.raw_secret_bytes());
        let derive = |purpose: &str, output: &mut [u8]| -> Result<()> {
            let info = serde_json::to_vec(&[
                "herdr-kit/mobile/2",
                origin,
                &computer.key,
                &phone.key,
                code,
                purpose,
            ])?;
            base.expand(&info, output)
                .map_err(|_| anyhow!("key unavailable"))
        };
        let direction = |purpose| -> Result<_> {
            let mut key = [0; 32];
            derive(purpose, &mut key)?;
            Ok(Direction {
                cipher: Aes256Gcm::new((&key).into()),
                number: 0,
            })
        };
        let mut check = [0; 4];
        derive("compare", &mut check)?;
        Ok(Session {
            pin: format!("{:06}", u32::from_be_bytes(check) % 1_000_000),
            out: direction("to phone")?,
            input: direction("to computer")?,
        })
    }
}

struct Direction {
    cipher: Aes256Gcm,
    number: u64,
}

impl Direction {
    fn next(&mut self) -> Result<[u8; 12]> {
        let mut bytes = [0; 12];
        bytes[4..].copy_from_slice(&self.number.to_be_bytes());
        self.number = self
            .number
            .checked_add(1)
            .ok_or_else(|| anyhow!("session ended"))?;
        Ok(bytes)
    }
}

pub(super) struct Session {
    pub pin: String,
    out: Direction,
    input: Direction,
}
impl Session {
    #[cfg(test)]
    pub(super) fn as_phone(&mut self) {
        std::mem::swap(&mut self.out, &mut self.input);
    }

    pub fn seal(&mut self, data: &str) -> Result<String> {
        let nonce = self.out.next()?;
        let data = self
            .out
            .cipher
            .encrypt(&Nonce::from(nonce), data.as_bytes())
            .map_err(|_| anyhow!("send failed"))?;
        Ok(B64.encode(data))
    }
    pub fn open(&mut self, data: &str) -> Result<String> {
        let nonce = self.input.next()?;
        let raw = B64.decode(data)?;
        let plain = self
            .input
            .cipher
            .decrypt(&Nonce::from(nonce), raw.as_slice())
            .map_err(|_| anyhow!("invalid message"))?;
        Ok(String::from_utf8(plain)?)
    }
}
