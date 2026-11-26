use crate::net::Identity;
use anyhow::{ensure, Result};
use ring::{
    rand::SystemRandom,
    signature::{self, KeyPair},
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub struct Proof {
    public: Vec<u8>,
    signature: Vec<u8>,
}
fn challenge(conn: &quinn::Connection) -> Result<[u8; 32]> {
    let mut bytes = [0; 32];
    conn.export_keying_material(&mut bytes, b"droplink-v1-sender", b"")
        .map_err(|_| anyhow::anyhow!("TLS exporter failed"))?;
    Ok(bytes)
}
impl Identity {
    fn signing_key(&self) -> Result<signature::EcdsaKeyPair> {
        signature::EcdsaKeyPair::from_pkcs8(
            &signature::ECDSA_P256_SHA256_ASN1_SIGNING,
            &self.key,
            &SystemRandom::new(),
        )
        .map_err(|_| anyhow::anyhow!("Invalid device key"))
    }
    pub fn sender_id(&self) -> Result<String> {
        Ok(crate::net::fingerprint(
            self.signing_key()?.public_key().as_ref(),
        ))
    }
    pub fn prove(&self, conn: &quinn::Connection) -> Result<Proof> {
        let key = self.signing_key()?;
        Ok(Proof {
            public: key.public_key().as_ref().to_vec(),
            signature: key
                .sign(&SystemRandom::new(), &challenge(conn)?)
                .map_err(|_| anyhow::anyhow!("Signing failed"))?
                .as_ref()
                .to_vec(),
        })
    }
}
impl Proof {
    pub fn verify(&self, conn: &quinn::Connection) -> Result<String> {
        ensure!(
            self.public.len() == 65 && self.signature.len() <= 72,
            "Invalid sender proof"
        );
        signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_ASN1, &self.public)
            .verify(&challenge(conn)?, &self.signature)
            .map_err(|_| anyhow::anyhow!("Sender authentication failed"))?;
        Ok(crate::net::fingerprint(&self.public))
    }
}
