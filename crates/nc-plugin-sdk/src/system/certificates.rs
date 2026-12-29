//! A server's certificate checked by the system itself: Windows keeps few trusted roots and brings another
//! when its own check asks for one, so a list of those it has (`rustls-native-certs`) misses good ones, on a
//! new or old system most of all (U19).

/// Whether the system trusts `chain` (DER; the server's own certificate first, then those it sent with it)
/// for the server `host` now: the names, the times and the use looked at, no revocation. False off Windows,
/// whose list of roots is whole. It may ask the network for a root, some seconds at most.
#[cfg(not(windows))]
pub fn is_server_trusted(_chain: &[&[u8]], _host: &str) -> bool {
    false
}

#[cfg(windows)]
pub use of_windows::is_server_trusted;

#[cfg(windows)]
mod of_windows {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Security::Cryptography::{
        AUTHTYPE_SERVER, CERT_CHAIN_CONTEXT, CERT_CHAIN_PARA, CERT_CHAIN_POLICY_PARA,
        CERT_CHAIN_POLICY_SSL, CERT_CHAIN_POLICY_STATUS, CERT_CONTEXT, CERT_STORE_ADD_ALWAYS,
        CERT_STORE_PROV_MEMORY, CertAddEncodedCertificateToStore, CertCloseStore,
        CertFreeCertificateChain, CertFreeCertificateContext, CertGetCertificateChain,
        CertOpenStore, CertVerifyCertificateChainPolicy, HCERTSTORE, HTTPSPolicyCallbackData,
        USAGE_MATCH_TYPE_OR, X509_ASN_ENCODING, szOID_PKIX_KP_SERVER_AUTH,
    };
    use windows_sys::core::PSTR;

    /// How long a root is waited for, in milliseconds.
    const PATIENCE: u32 = 10_000;

    /// The certificates the server sent, in a store of their own; the first one's context.
    struct Sent {
        store: HCERTSTORE,
        first: *mut CERT_CONTEXT,
    }

    impl Sent {
        fn new(chain: &[&[u8]]) -> Option<Self> {
            // SAFETY: a store in memory: no parameters.
            let store = unsafe { CertOpenStore(CERT_STORE_PROV_MEMORY, 0, 0, 0, null()) };
            if store.is_null() {
                return None;
            }
            let mut sent = Self {
                store,
                first: null_mut(),
            };
            for (index, der) in chain.iter().enumerate() {
                let size = u32::try_from(der.len()).ok()?;
                let context = if index == 0 {
                    &raw mut sent.first
                } else {
                    null_mut()
                };
                // SAFETY: `der` is alive and `size` long; the context asked for goes into a live field.
                let added = unsafe {
                    CertAddEncodedCertificateToStore(
                        store,
                        X509_ASN_ENCODING,
                        der.as_ptr(),
                        size,
                        CERT_STORE_ADD_ALWAYS,
                        context,
                    )
                };
                // Another one that cannot be read is left out: the chain may do without it.
                if added == 0 && index == 0 {
                    return None;
                }
            }
            (!sent.first.is_null()).then_some(sent)
        }
    }

    impl Drop for Sent {
        fn drop(&mut self) {
            // SAFETY: both were made here and are let go once.
            unsafe {
                if !self.first.is_null() {
                    CertFreeCertificateContext(self.first);
                }
                CertCloseStore(self.store, 0);
            }
        }
    }

    /// A chain the system built.
    struct Built(*mut CERT_CHAIN_CONTEXT);

    impl Built {
        fn new(sent: &Sent) -> Option<Self> {
            let mut usage: [PSTR; 1] = [szOID_PKIX_KP_SERVER_AUTH.cast_mut()];
            // As far as Windows 7 knows the structure.
            let known = std::mem::offset_of!(CERT_CHAIN_PARA, pStrongSignPara);
            let mut wanted = CERT_CHAIN_PARA {
                cbSize: u32::try_from(known).ok()?,
                dwUrlRetrievalTimeout: PATIENCE,
                ..CERT_CHAIN_PARA::default()
            };
            wanted.RequestedUsage.dwType = USAGE_MATCH_TYPE_OR;
            wanted.RequestedUsage.Usage.cUsageIdentifier = 1;
            wanted.RequestedUsage.Usage.rgpszUsageIdentifier = usage.as_mut_ptr();
            let mut chain = null_mut();
            // SAFETY: the context and its store are live; `wanted` and `usage` live through the call.
            let built = unsafe {
                CertGetCertificateChain(
                    null_mut(),
                    sent.first,
                    null(),
                    sent.store,
                    &raw const wanted,
                    0,
                    null(),
                    &raw mut chain,
                )
            };
            (built != 0 && !chain.is_null()).then_some(Self(chain))
        }

        /// What Windows' own rules for a server say of it.
        fn is_good_for(&self, host: &str) -> bool {
            let mut name: Vec<u16> = host.encode_utf16().chain([0]).collect();
            let size = |bytes: usize| u32::try_from(bytes).unwrap_or(0);
            let mut server = HTTPSPolicyCallbackData {
                dwAuthType: AUTHTYPE_SERVER,
                pwszServerName: name.as_mut_ptr(),
                ..HTTPSPolicyCallbackData::default()
            };
            server.Anonymous.cbStruct = size(size_of::<HTTPSPolicyCallbackData>());
            let asked = CERT_CHAIN_POLICY_PARA {
                cbSize: size(size_of::<CERT_CHAIN_POLICY_PARA>()),
                dwFlags: 0,
                pvExtraPolicyPara: (&raw mut server).cast(),
            };
            let mut status = CERT_CHAIN_POLICY_STATUS {
                cbSize: size(size_of::<CERT_CHAIN_POLICY_STATUS>()),
                ..CERT_CHAIN_POLICY_STATUS::default()
            };
            // SAFETY: the chain is live; the structures and the name they point at live through the call.
            let told = unsafe {
                CertVerifyCertificateChainPolicy(
                    CERT_CHAIN_POLICY_SSL,
                    self.0,
                    &raw const asked,
                    &raw mut status,
                )
            };
            told != 0 && status.dwError == 0
        }
    }

    impl Drop for Built {
        fn drop(&mut self) {
            // SAFETY: the chain got above, let go once.
            unsafe { CertFreeCertificateChain(self.0) };
        }
    }

    pub fn is_server_trusted(chain: &[&[u8]], host: &str) -> bool {
        // A name cut at a zero would be another one's.
        if host.is_empty() || host.contains('\0') {
            return false;
        }
        Sent::new(chain)
            .and_then(|sent| Built::new(&sent).map(|built| built.is_good_for(host)))
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_no_certificate_is_not_trusted() {
        assert!(!is_server_trusted(&[], "example.org"));
        assert!(!is_server_trusted(&[b"no certificate"], "example.org"));
        assert!(!is_server_trusted(&[b"no certificate"], ""));
    }
}
