//! Matching de CPC (regla §4.3) y exclusión de procesos DIRECT / Ínfima Cuantía.
//!
//! Un CPC de usuario de 5 dígitos cubre todos los CPC hijos de 9 dígitos por
//! prefijo; un CPC de 9 dígitos es exacto. Los procesos DIRECT e Ínfima
//! Cuantía NUNCA generan alertas.

/// Proceso interno mínimo que necesita el matching de CPC.
///
/// `metodo` es el código canónico interno del método de contratación como
/// `String` por ahora; el mapeo OCDS → método interno es tarea de Task 4.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proceso {
    pub ocid: String,
    pub metodo: String,
}

impl Proceso {
    /// `true` si el método es DIRECT o Ínfima Cuantía (nunca generan alerta).
    ///
    /// Robusto a mayúsculas, espacios extremos y acentos: normaliza bajando a
    /// minúsculas, recortando y mapeando í→i, á→a, é→e, ó→o, ú→u, ñ→n antes
    /// de comparar contra los códigos canónicos.
    pub fn metodo_es_directo_infima(&self) -> bool {
        let normalizado: String = self
            .metodo
            .trim()
            .to_lowercase()
            .chars()
            .map(|c| match c {
                'í' => 'i',
                'á' => 'a',
                'é' => 'e',
                'ó' => 'o',
                'ú' => 'u',
                'ñ' => 'n',
                otro => otro,
            })
            .collect();
        matches!(
            normalizado.as_str(),
            "infima-cuantia" | "infima cuantia" | "direct" | "directo"
        )
    }

    #[cfg(test)]
    fn fixture_con_metodo(metodo: &str) -> Self {
        Self {
            ocid: "ocid-test".to_string(),
            metodo: metodo.to_string(),
        }
    }
}

/// ¿El CPC del ítem coincide con un CPC de interés del usuario? (§4.3)
///
/// El CPC de usuario debe tener 5 o 9 dígitos numéricos; si no, no coincide.
/// Un CPC de 5 dígitos cubre a sus hijos de 9 por prefijo; uno de 9 es exacto.
pub fn matches_cpc(user_cpc: &str, item_cpc: &str) -> bool {
    let (u, i) = (user_cpc.trim(), item_cpc.trim());
    if !(u.len() == 5 || u.len() == 9) || !u.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if !i.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    i.starts_with(u) // 5 cubre hijas de 9; 9 = exacto
}

/// ¿El proceso debe generar una alerta para este ítem?
///
/// DIRECT / Ínfima Cuantía nunca alertan; en el resto de métodos, alerta si
/// algún CPC de interés del usuario coincide con el CPC del ítem.
pub fn genera_alerta(p: &Proceso, cpc_item: &str, mis_cpcs: &[String]) -> bool {
    !p.metodo_es_directo_infima() && mis_cpcs.iter().any(|c| matches_cpc(c, cpc_item))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpc5_cubre_cpc9_hijo_y_cpc9_es_exacto() {
        assert!(matches_cpc("12345", "123456789"));
        assert!(!matches_cpc("12345", "999456789"));
        assert!(matches_cpc("123456789", "123456789"));
        assert!(!matches_cpc("123", "123456789")); // longitud inválida
        assert!(!matches_cpc("12a45", "12a456789")); // no numérico
    }

    #[test]
    fn infima_cuantia_nunca_alerta() {
        assert!(!genera_alerta(
            &Proceso::fixture_con_metodo("infima-cuantia"),
            "123456789",
            &["12345".to_string()]
        ));
        assert!(genera_alerta(
            &Proceso::fixture_con_metodo("subasta-inversa"),
            "123456789",
            &["12345".to_string()]
        ));
    }

    #[test]
    fn metodo_directo_infima_robusto_a_mayusculas_espacios_y_acentos() {
        assert!(Proceso::fixture_con_metodo("Ínfima Cuantía").metodo_es_directo_infima());
        assert!(Proceso::fixture_con_metodo(" DIRECT ").metodo_es_directo_infima());
        assert!(Proceso::fixture_con_metodo("infima-cuantia").metodo_es_directo_infima());
        assert!(Proceso::fixture_con_metodo("infima cuantia").metodo_es_directo_infima());
        assert!(Proceso::fixture_con_metodo("directo").metodo_es_directo_infima());
        assert!(!Proceso::fixture_con_metodo("subasta-inversa").metodo_es_directo_infima());
        assert!(!Proceso::fixture_con_metodo("menor-cuantia").metodo_es_directo_infima());
    }
}
