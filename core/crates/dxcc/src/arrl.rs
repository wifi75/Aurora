//! Elenco delle entita' DXCC dell'ARRL (enumerazione `DXCC_Entity_Code` della specifica ADIF 3.1.6) e passaggio dal numero o dal nome ARRL
//! scritti in un log (`<DXCC:n>`, `<COUNTRY:n>`) al paese di `cty.dat`.
//!
//! `arrl_entities.csv` ha per ogni numero il nome ARRL, se l'entita' e' cancellata e il prefisso principale del paese in `cty.dat`: il
//! collegamento passa dal prefisso, che non cambia quando un file chiama il paese in un altro modo («Fed. Rep. of Germany» e «FEDERAL REPUBLIC
//! OF GERMANY»). Le entita' cancellate non hanno paese in `cty.dat`: non contano nella scheda DXCC (che elenca solo i paesi attuali).

use crate::DxccDb;
use std::sync::LazyLock;

/// Un'entita' dell'elenco ARRL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrlEntity {
    pub code: u16,
    /// Nome come nella specifica ADIF (maiuscolo).
    pub name: String,
    pub deleted: bool,
    /// Prefisso principale del paese in `cty.dat` (vuoto per le cancellate).
    pub cty_prefix: String,
}

/// Dove porta il paese scritto in un QSO.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrlMatch {
    /// Un paese DXCC attuale: indice nel `DxccDb`.
    Entity(usize),
    /// Entita' cancellata dall'ARRL: il QSO non conta tra i paesi attuali.
    Deleted,
    /// `DXCC` = 0: la stazione non e' in nessuna entita' DXCC (mare, spazio).
    NotDxcc,
    /// Il log non dice il paese, o lo dice in un modo che non si riconosce: si deduce dal nominativo.
    Unknown,
}

const CSV: &str = include_str!("arrl_entities.csv");

static ENTITIES: LazyLock<Vec<ArrlEntity>> = LazyLock::new(|| CSV.lines().skip(1).filter_map(parse_line).collect());

/// `numero,"nome",si|no,prefisso`
fn parse_line(line: &str) -> Option<ArrlEntity> {
    let (code, rest) = line.split_once(',')?;
    let rest = rest.strip_prefix('"')?;
    let (name, rest) = rest.split_once("\",")?;
    let (deleted, prefix) = rest.split_once(',')?;
    Some(ArrlEntity { code: code.trim().parse().ok()?, name: name.to_string(), deleted: deleted.trim() == "si", cty_prefix: prefix.trim().to_string() })
}

/// Tutte le entita' dell'elenco ARRL (attuali e cancellate, senza lo 0).
pub fn arrl_entities() -> &'static [ArrlEntity] {
    &ENTITIES
}

/// Nome confrontabile: maiuscolo, solo lettere e cifre, «I.»/«IS.»/«ISLAND(S)» come `IS`, «SAINT» come `ST`, `&` come `AND`.
fn normalize(name: &str) -> String {
    let upper = name.to_uppercase().replace('&', " AND ");
    let words: Vec<String> = upper
        .split(|c: char| c.is_whitespace() || c == '.' || c == ',' || c == '(' || c == ')' || c == '-')
        .filter(|w| !w.is_empty())
        .map(|w| match w {
            "I" | "IS" | "ISLAND" | "ISLANDS" => "IS".to_string(),
            "SAINT" => "ST".to_string(),
            other => other.chars().filter(char::is_ascii_alphanumeric).collect(),
        })
        .collect();
    words.concat()
}

impl DxccDb {
    /// Il paese DXCC attuale (non WAE) con questo prefisso principale.
    fn entity_by_main_prefix(&self, prefix: &str) -> Option<usize> {
        (0..self.len()).find(|&i| {
            let e = self.entity(i);
            !e.wae && e.prefix.eq_ignore_ascii_case(prefix)
        })
    }

    fn arrl_to_match(&self, e: &ArrlEntity) -> ArrlMatch {
        if e.deleted {
            return ArrlMatch::Deleted;
        }
        self.entity_by_main_prefix(&e.cty_prefix).map_or(ArrlMatch::Unknown, ArrlMatch::Entity)
    }

    /// Il paese di un numero DXCC dell'ARRL (`<DXCC:n>`).
    pub fn arrl_code(&self, code: u16) -> ArrlMatch {
        if code == 0 {
            return ArrlMatch::NotDxcc;
        }
        arrl_entities().iter().find(|e| e.code == code).map_or(ArrlMatch::Unknown, |e| self.arrl_to_match(e))
    }

    /// Il paese di un nome (`<COUNTRY:n>`): nome ARRL o nome di `cty.dat`, senza badare a maiuscole, punti e abbreviazioni di «isola».
    pub fn arrl_country(&self, name: &str) -> ArrlMatch {
        let key = normalize(name);
        if key.is_empty() {
            return ArrlMatch::Unknown;
        }
        if let Some(e) = arrl_entities().iter().find(|e| normalize(&e.name) == key) {
            return self.arrl_to_match(e);
        }
        (0..self.len()).find(|&i| !self.entity(i).wae && normalize(&self.entity(i).name) == key).map_or(ArrlMatch::Unknown, ArrlMatch::Entity)
    }

    /// Il paese scritto in un QSO: prima il numero DXCC, poi il nome; `Unknown` se nessuno dei due si riconosce.
    pub fn arrl_resolve(&self, code: Option<u16>, country: &str) -> ArrlMatch {
        match code.map(|c| self.arrl_code(c)) {
            Some(found) if found != ArrlMatch::Unknown => found,
            _ => self.arrl_country(country),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_has_340_current_entities() {
        let current = arrl_entities().iter().filter(|e| !e.deleted).count();
        assert_eq!(current, 340);
        assert!(arrl_entities().iter().filter(|e| !e.deleted).all(|e| !e.cty_prefix.is_empty()));
        assert!(arrl_entities().iter().filter(|e| e.deleted).all(|e| e.cty_prefix.is_empty()));
    }

    #[test]
    fn names_are_normalized() {
        assert_eq!(normalize("AVES I."), normalize("Aves Island"));
        assert_eq!(normalize("SAINT MARTIN"), normalize("St. Martin"));
        assert_eq!(normalize("ANTIGUA & BARBUDA"), normalize("Antigua & Barbuda"));
    }
}
