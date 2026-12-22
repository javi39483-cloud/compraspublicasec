//! Firma electrónica de documentos con un certificado PKCS#12 (`.p12`).
//!
//! Todo ocurre en local: el certificado y su clave se leen del archivo que
//! elige el usuario, se usan para firmar y NO se guardan en ningún lado.

use serde::{Deserialize, Serialize};

use crate::commands::CommandError;

/// Resultado de firmar un contenido con un `.p12`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultadoFirma {
    /// Nombre del firmante (subject del certificado).
    pub firmante: String,
    /// Autoridad emisora (issuer del certificado).
    pub emisor: String,
    /// Número de serie del certificado.
    pub serial: String,
    /// Inicio de validez (texto del certificado).
    pub valido_desde: String,
    /// Fin de validez (texto del certificado).
    pub valido_hasta: String,
    /// `true` si el certificado está vigente hoy.
    pub vigente: bool,
    /// Algoritmo de firma usado (p. ej. `RSA PKCS#1 v1.5 + SHA-256`).
    pub algoritmo: String,
    /// Firma en base64 (sobre el contenido en UTF-8).
    pub firma_base64: String,
    /// Certificado X.509 del firmante en base64 (DER).
    pub certificado_base64: String,
    /// Huella SHA-256 del certificado en hexadecimal.
    pub huella_sha256: String,
}

fn error_p12() -> CommandError {
    CommandError {
        codigo: "P12_INVALIDO".to_string(),
        mensaje: "No se pudo leer el certificado .p12. Verifica el archivo.".to_string(),
    }
}

fn error_clave() -> CommandError {
    CommandError {
        codigo: "P12_CLAVE".to_string(),
        mensaje: "La contraseña del certificado no es correcta.".to_string(),
    }
}

/// Escribe una longitud DER (corta o larga).
fn escribir_longitud(salida: &mut Vec<u8>, l: usize) {
    if l < 0x80 {
        salida.push(l as u8);
    } else {
        let bytes = l.to_be_bytes();
        let ini = bytes
            .iter()
            .position(|b| *b != 0)
            .unwrap_or(bytes.len() - 1);
        salida.push(0x80 | (bytes.len() - ini) as u8);
        salida.extend_from_slice(&bytes[ini..]);
    }
}

/// Concatena el contenido de una secuencia de OCTET STRING ya en DER.
fn concatenar_octetos(datos: &[u8]) -> Vec<u8> {
    let mut salida = Vec::new();
    let mut pos = 0usize;
    while pos + 2 <= datos.len() {
        let tag = datos[pos];
        let l = datos[pos + 1] as usize;
        let ini = pos + 2;
        let fin = ini + l;
        if fin > datos.len() || tag != 0x04 {
            return datos.to_vec();
        }
        salida.extend_from_slice(&datos[ini..fin]);
        pos = fin;
    }
    salida
}

/// Convierte BER (longitudes indefinidas, OCTET STRING construido) a DER:
/// lo que necesitan los parsers estrictos para leer un `.p12` exportado por
/// herramientas antiguas.
pub fn ber_a_der(entrada: &[u8]) -> Result<Vec<u8>, CommandError> {
    fn tlv(datos: &[u8], pos: &mut usize, salida: &mut Vec<u8>) -> Result<(), CommandError> {
        let tag = *datos.get(*pos).ok_or_else(error_p12)?;
        *pos += 1;
        let indefinida = datos.get(*pos) == Some(&0x80);
        let longitud;
        if indefinida {
            *pos += 1;
            longitud = None;
        } else {
            let primer = *datos.get(*pos).ok_or_else(error_p12)?;
            *pos += 1;
            if primer & 0x80 == 0 {
                longitud = Some(primer as usize);
            } else {
                let n = (primer & 0x7F) as usize;
                if n == 0 || n > 4 {
                    return Err(error_p12());
                }
                let mut l = 0usize;
                for _ in 0..n {
                    l = (l << 8) | *datos.get(*pos).ok_or_else(error_p12)? as usize;
                    *pos += 1;
                }
                longitud = Some(l);
            }
        }
        let construido = tag & 0x20 != 0;
        let mut contenido: Vec<u8> = Vec::new();
        match longitud {
            None => loop {
                if datos.get(*pos) == Some(&0) && datos.get(*pos + 1) == Some(&0) {
                    *pos += 2;
                    break;
                }
                tlv(datos, pos, &mut contenido)?;
            },
            Some(l) => {
                let fin = pos.checked_add(l).ok_or_else(error_p12)?;
                if fin > datos.len() {
                    return Err(error_p12());
                }
                if construido {
                    let mut p = *pos;
                    while p < fin {
                        tlv(datos, &mut p, &mut contenido)?;
                    }
                    *pos = fin;
                } else {
                    contenido.extend_from_slice(&datos[*pos..fin]);
                    *pos = fin;
                }
            }
        }
        // OCTET STRING construido → primitivo (exigido por DER).
        let (tag_salida, contenido) = if tag == 0x24 {
            (0x04, concatenar_octetos(&contenido))
        } else {
            (tag, contenido)
        };
        salida.push(tag_salida);
        escribir_longitud(salida, contenido.len());
        salida.extend_from_slice(&contenido);
        Ok(())
    }

    let mut salida = Vec::new();
    let mut pos = 0usize;
    tlv(entrada, &mut pos, &mut salida)?;
    Ok(salida)
}

/// Lee un TLV DER en `pos`: devuelve (tag, inicio del contenido, fin).
fn leer_tlv(datos: &[u8], pos: usize) -> Option<(u8, usize, usize)> {
    let tag = *datos.get(pos)?;
    let mut p = pos + 1;
    let primer = *datos.get(p)?;
    p += 1;
    let l = if primer & 0x80 == 0 {
        primer as usize
    } else {
        let n = (primer & 0x7F) as usize;
        if n == 0 || n > 4 {
            return None;
        }
        let mut l = 0usize;
        for _ in 0..n {
            l = (l << 8) | *datos.get(p)? as usize;
            p += 1;
        }
        l
    };
    let fin = p.checked_add(l)?;
    if fin > datos.len() {
        return None;
    }
    Some((tag, p, fin))
}

/// Normaliza un PFX para los parsers estrictos:
/// 1. BER → DER (longitudes indefinidas, OCTET STRING construido).
/// 2. Normaliza también el contenido del `authSafe` (AuthenticatedSafe),
///    que suele venir en BER dentro del OCTET STRING.
/// 3. Quita el `MacData` opcional: algunos exportadores lo dejan con un MAC
///    que no valida aunque la contraseña sea correcta. La contraseña se
///    sigue validando al descifrar las bolsas (clave y certificados).
pub fn normalizar_pfx(bytes: &[u8]) -> Result<Vec<u8>, CommandError> {
    let der = ber_a_der(bytes)?;
    let (_, ini, fin) = leer_tlv(&der, 0).ok_or_else(error_p12)?;
    let mut hijos: Vec<(usize, usize)> = Vec::new();
    let mut p = ini;
    while p < fin {
        let (_, _, f) = leer_tlv(&der, p).ok_or_else(error_p12)?;
        hijos.push((p, f));
        p = f;
    }
    if hijos.len() < 2 {
        return Ok(der);
    }
    let (auth_ini, auth_fin) = (hijos[1].0, hijos[1].1);
    // ContentInfo ::= SEQUENCE { contentType OID, content [0] EXPLICIT ANY }
    let (_, ci_ini, _) = leer_tlv(&der, auth_ini).ok_or_else(error_p12)?;
    let mut q = ci_ini;
    let mut rango_octeto: Option<(usize, usize)> = None;
    while q < auth_fin {
        let (tag, i, f) = leer_tlv(&der, q).ok_or_else(error_p12)?;
        if tag == 0xA0 {
            if let Some((ot, oi, of)) = leer_tlv(&der, i) {
                if ot == 0x04 {
                    rango_octeto = Some((oi, of));
                }
            }
        }
        q = f;
    }
    let Some((oi, of)) = rango_octeto else {
        return Ok(der[..auth_fin].to_vec());
    };
    let contenido = &der[oi..of];
    let normalizado = if contenido.starts_with(&[0x30]) {
        ber_a_der(contenido)?
    } else {
        contenido.to_vec()
    };
    let contenido_pfx: Vec<u8> = [
        &der[ini..oi][..],
        &normalizado[..],
        &der[of..auth_fin][..],
    ]
    .concat();
    let mut salida = vec![0x30];
    escribir_longitud(&mut salida, contenido_pfx.len());
    salida.extend_from_slice(&contenido_pfx);
    Ok(salida)
}

/// Firma `contenido` (UTF-8) con el certificado `.p12` indicado y su clave.
pub fn firmar_con_p12(
    ruta_p12: &str,
    password: &str,
    contenido: &str,
) -> Result<ResultadoFirma, CommandError> {
    use base64::Engine as _;
    use keystore_core::{KeyStoreFormat as _, Password};
    use keystore_pkcs12::{Pkcs12Store, SafeBag};
    use rsa::pkcs8::DecodePrivateKey as _;
    use rsa::signature::{SignatureEncoding as _, Signer as _};
    use x509_cert::der::Decode as _;

    let bytes = std::fs::read(ruta_p12).map_err(|_| error_p12())?;
    // Primero el archivo tal cual (valida también el MAC); si un exportador
    // antiguo lo dejó en BER o con MAC inválido, se normaliza y reintenta.
    let store = match Pkcs12Store::parse(&bytes, &Password::from(password)) {
        Ok(store) => store,
        Err(_) => {
            let der = normalizar_pfx(&bytes)?;
            Pkcs12Store::parse(&der, &Password::from(password)).map_err(|_| error_clave())?
        }
    };

    let mut clave_der: Option<Vec<u8>> = None;
    let mut cert_der: Option<Vec<u8>> = None;
    for bag in store.bags() {
        match bag {
            SafeBag::Key(k) => {
                if clave_der.is_none() {
                    clave_der = Some(k.key.0.clone());
                }
            }
            SafeBag::Cert(c) => {
                if cert_der.is_none() {
                    cert_der = Some(c.cert.0.clone());
                }
            }
            _ => {}
        }
    }
    let clave_der = clave_der.ok_or_else(error_p12)?;
    let cert_der = cert_der.ok_or_else(error_p12)?;

    let cert = x509_cert::Certificate::from_der(&cert_der).map_err(|_| error_p12())?;
    let validez = &cert.tbs_certificate.validity;

    let clave = rsa::RsaPrivateKey::from_pkcs8_der(&clave_der).map_err(|_| error_clave())?;
    let firmador = rsa::pkcs1v15::SigningKey::<sha2::Sha256>::new(clave);
    let firma = firmador.sign(contenido.as_bytes());

    let b64 = base64::engine::general_purpose::STANDARD;
    let huella: String = {
        use sha2::Digest as _;
        sha2::Sha256::digest(&cert_der)
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect()
    };

    Ok(ResultadoFirma {
        firmante: cert.tbs_certificate.subject.to_string(),
        emisor: cert.tbs_certificate.issuer.to_string(),
        serial: cert.tbs_certificate.serial_number.to_string(),
        valido_desde: validez.not_before.to_string(),
        valido_hasta: validez.not_after.to_string(),
        vigente: vigente_hoy(validez),
        algoritmo: "RSA PKCS#1 v1.5 + SHA-256".to_string(),
        firma_base64: b64.encode(firma.to_vec()),
        certificado_base64: b64.encode(&cert_der),
        huella_sha256: huella,
    })
}

/// ¿El certificado está vigente hoy? Compara la fecha actual con su validez.
fn vigente_hoy(validez: &x509_cert::time::Validity) -> bool {
    use x509_cert::der::DateTime;
    let ahora = chrono::Utc::now();
    let convertir = |t: &x509_cert::time::Time| -> Option<chrono::DateTime<chrono::Utc>> {
        match t {
            x509_cert::time::Time::UtcTime(u) => {
                let dt: DateTime = u.to_date_time();
                chrono::DateTime::from_timestamp(dt.unix_duration().as_secs() as i64, 0)
            }
            x509_cert::time::Time::GeneralTime(g) => {
                let dt: DateTime = g.to_date_time();
                chrono::DateTime::from_timestamp(dt.unix_duration().as_secs() as i64, 0)
            }
        }
    };
    match (convertir(&validez.not_before), convertir(&validez.not_after)) {
        (Some(desde), Some(hasta)) => ahora >= desde && ahora <= hasta,
        _ => false,
    }
}

/// Verifica que `firma_base64` corresponda a `contenido` con el certificado
/// (X.509 DER en base64) indicado. No valida la cadena de confianza.
pub fn verificar_firma(
    contenido: &str,
    firma_base64: &str,
    certificado_base64: &str,
) -> Result<bool, CommandError> {
    use base64::Engine as _;
    use rsa::pkcs8::DecodePublicKey as _;
    use rsa::signature::Verifier as _;
    use x509_cert::der::{Decode as _, Encode as _};

    let b64 = base64::engine::general_purpose::STANDARD;
    let firma_bytes = b64.decode(firma_base64).map_err(|_| error_p12())?;
    let cert_der = b64.decode(certificado_base64).map_err(|_| error_p12())?;
    let cert = x509_cert::Certificate::from_der(&cert_der).map_err(|_| error_p12())?;
    let spki_der = cert
        .tbs_certificate
        .subject_public_key_info
        .to_der()
        .map_err(|_| error_p12())?;
    let clave_publica =
        rsa::RsaPublicKey::from_public_key_der(&spki_der).map_err(|_| error_p12())?;
    let verificador = rsa::pkcs1v15::VerifyingKey::<sha2::Sha256>::new(clave_publica);
    let firma =
        rsa::pkcs1v15::Signature::try_from(firma_bytes.as_slice()).map_err(|_| error_p12())?;
    Ok(verificador.verify(contenido.as_bytes(), &firma).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prueba manual con un certificado real: se indica por variables de
    /// entorno para no guardar la ruta ni la clave en el código.
    /// `COMPRAS_P12_RUTA=... COMPRAS_P12_CLAVE=... cargo test -- --ignored`.
    #[test]
    #[ignore = "manual: requiere un .p12 real en COMPRAS_P12_RUTA/COMPRAS_P12_CLAVE"]
    fn depurar_p12() {
        use keystore_core::{KeyStoreFormat as _, Password};
        use keystore_pkcs12::Pkcs12Store;
        let ruta = std::env::var("COMPRAS_P12_RUTA").expect("COMPRAS_P12_RUTA");
        let clave = std::env::var("COMPRAS_P12_CLAVE").expect("COMPRAS_P12_CLAVE");
        let bytes = std::fs::read(&ruta).expect("leer p12");
        for (etiqueta, datos) in [
            ("original", bytes.clone()),
            ("normalizado", normalizar_pfx(&bytes).expect("normalizar pfx")),
        ] {
            match Pkcs12Store::parse(&datos, &Password::from(clave.as_str())) {
                Ok(s) => eprintln!(
                    "{etiqueta} parse OK: safes={} bags={} mac={}",
                    s.safes.len(),
                    s.bags().count(),
                    s.mac.is_some()
                ),
                Err(e) => eprintln!("{etiqueta} parse ERROR: {e:?}"),
            }
        }
    }

    #[test]
    #[ignore = "manual: requiere un .p12 real en COMPRAS_P12_RUTA/COMPRAS_P12_CLAVE"]
    fn firma_con_p12_real_y_verifica() {
        let ruta = std::env::var("COMPRAS_P12_RUTA").expect("COMPRAS_P12_RUTA");
        let clave = std::env::var("COMPRAS_P12_CLAVE").expect("COMPRAS_P12_CLAVE");
        let contenido = "Certificado de integridad de prueba";
        let resultado = firmar_con_p12(&ruta, &clave, contenido).expect("firmar");
        eprintln!(
            "firmante: {}\nemisor: {}\nserial: {}\nvalidez: {} - {} (vigente: {})\nhuella: {}",
            resultado.firmante,
            resultado.emisor,
            resultado.serial,
            resultado.valido_desde,
            resultado.valido_hasta,
            resultado.vigente,
            resultado.huella_sha256
        );
        assert!(!resultado.firma_base64.is_empty());
        let ok = verificar_firma(
            contenido,
            &resultado.firma_base64,
            &resultado.certificado_base64,
        )
        .expect("verificar");
        assert!(ok, "la firma debe verificar con su certificado");
        let alterado = verificar_firma(
            "otro contenido",
            &resultado.firma_base64,
            &resultado.certificado_base64,
        )
        .expect("verificar alterado");
        assert!(!alterado);
        assert!(firmar_con_p12(&ruta, "clave-incorrecta", contenido).is_err());
    }
}
