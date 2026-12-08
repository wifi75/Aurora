//! Stati USA e province canadesi (premi WAS e Canadaward/RAC): i codici ADIF e cio' che si puo' dire dal solo nominativo.
//!
//! Negli USA il nominativo NON dice lo stato (dal 1978 il numero non segue piu' la residenza): lo stato si prende dal log (`STATE` dei QSO
//! gia' fatti con la stazione) o dalle ricerche online; si ricava dal paese solo per Alaska e Hawaii, che sono paesi DXCC a parte. In Canada
//! invece la cifra del prefisso segue la provincia (politica dei nominativi di ISED Canada, RIC-9): VE1/VA1 Nuova Scozia, VE2/VA2 Quebec,
//! VE3/VA3 Ontario, VE4/VA4 Manitoba, VE5/VA5 Saskatchewan, VE6/VA6 Alberta, VE7/VA7 Columbia Britannica, VE8 Territori del Nord-Ovest,
//! VE9 Nuovo Brunswick, VO1/VO2 Terranova e Labrador, VY0 Nunavut, VY1 Yukon, VY2 Isola del Principe Edoardo. I prefissi speciali (VC, VG,
//! VX, CF-CK, CY, CZ, XJ-XO) seguono la stessa cifra.

/// I 50 stati del WAS (codici ADIF `STATE`), in ordine alfabetico del codice.
pub const US_STATES: [&str; 50] = [
    "AK", "AL", "AR", "AZ", "CA", "CO", "CT", "DE", "FL", "GA", "HI", "IA", "ID", "IL", "IN", "KS", "KY", "LA", "MA", "MD", "ME", "MI", "MN", "MO", "MS",
    "MT", "NC", "ND", "NE", "NH", "NJ", "NM", "NV", "NY", "OH", "OK", "OR", "PA", "RI", "SC", "SD", "TN", "TX", "UT", "VA", "VT", "WA", "WI", "WV", "WY",
];

/// Le 13 province e territori canadesi (codici ADIF `STATE` per il Canada).
pub const CA_PROVINCES: [&str; 13] = ["AB", "BC", "MB", "NB", "NL", "NS", "NT", "NU", "ON", "PE", "QC", "SK", "YT"];

/// A quale premio appartiene un paese di `cty.dat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Region {
    /// Stati Uniti, Alaska, Hawaii: WAS.
    Us,
    /// Canada: province e territori.
    Canada,
}

impl Region {
    /// Il premio di un paese, dal nome di `cty.dat`.
    pub fn of_country(name: &str) -> Option<Region> {
        match name {
            "United States" | "Alaska" | "Hawaii" => Some(Region::Us),
            "Canada" => Some(Region::Canada),
            _ => None,
        }
    }

    /// Il codice e' uno stato o una provincia di questo premio.
    pub fn is_valid(self, code: &str) -> bool {
        match self {
            Region::Us => US_STATES.contains(&code),
            Region::Canada => CA_PROVINCES.contains(&code),
        }
    }

    /// Prefisso della chiave usata negli insiemi dei lavorati (`US:CA`, `VE:ON`).
    pub fn key(self, code: &str) -> String {
        match self {
            Region::Us => format!("US:{code}"),
            Region::Canada => format!("VE:{code}"),
        }
    }
}

/// Lo stato che il paese da solo dice: Alaska e Hawaii.
pub fn state_of_country(name: &str) -> Option<&'static str> {
    match name {
        "Alaska" => Some("AK"),
        "Hawaii" => Some("HI"),
        _ => None,
    }
}

/// La provincia canadese dal nominativo (vedi sopra); `None` se il nominativo non ha un prefisso canadese con cifra valida (VE0 = in mare).
/// Con una barra conta la parte con il prefisso canadese piu' corto (`VE3ABC/VE7` -> `VE7`, `W1ABC/VE2` -> `VE2`).
pub fn canada_province(call: &str) -> Option<&'static str> {
    let call = call.trim().to_uppercase();
    let mut parts: Vec<&str> = call.split('/').filter(|p| !p.is_empty()).collect();
    parts.sort_by_key(|p| p.len());
    parts.into_iter().find_map(province_of_part)
}

fn province_of_part(part: &str) -> Option<&'static str> {
    let bytes = part.as_bytes();
    let digit_at = bytes.iter().position(u8::is_ascii_digit)?;
    if digit_at != 2 {
        return None;
    }
    let prefix = &part[..2];
    let digit = bytes[2] - b'0';
    match prefix {
        "VO" => matches!(digit, 1 | 2).then_some("NL"),
        "VY" => match digit {
            0 => Some("NU"),
            1 => Some("YT"),
            2 => Some("PE"),
            _ => None,
        },
        "VA" | "VE" | "VB" | "VC" | "VG" | "VX" | "CF" | "CG" | "CH" | "CI" | "CJ" | "CK" | "CY" | "CZ" | "XJ" | "XK" | "XL" | "XM" | "XN" | "XO" => match digit {
            1 => Some("NS"),
            2 => Some("QC"),
            3 => Some("ON"),
            4 => Some("MB"),
            5 => Some("SK"),
            6 => Some("AB"),
            7 => Some("BC"),
            8 => Some("NT"),
            9 => Some("NB"),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_canadian_prefix_digit_gives_the_province() {
        assert_eq!(canada_province("VE3ABC"), Some("ON"));
        assert_eq!(canada_province("va7xyz"), Some("BC"));
        assert_eq!(canada_province("VE9AA"), Some("NB"));
        assert_eq!(canada_province("VE8AB"), Some("NT"));
        assert_eq!(canada_province("VO2AC"), Some("NL"));
        assert_eq!(canada_province("VY0ABC"), Some("NU"));
        assert_eq!(canada_province("VY2ZZ"), Some("PE"));
        assert_eq!(canada_province("VC3X"), Some("ON"), "prefisso speciale");
    }

    #[test]
    fn portable_and_unknown_calls() {
        assert_eq!(canada_province("VE3ABC/VE7"), Some("BC"));
        assert_eq!(canada_province("W1ABC/VE2"), Some("QC"));
        assert_eq!(canada_province("VE3ABC/P"), Some("ON"));
        assert_eq!(canada_province("VE0ABC"), None, "in mare");
        assert_eq!(canada_province("VY9AA"), None);
        assert_eq!(canada_province("K1ABC"), None);
        assert_eq!(canada_province("V31AB"), None);
        assert_eq!(canada_province(""), None);
    }

    #[test]
    fn regions_and_codes() {
        assert_eq!(Region::of_country("Hawaii"), Some(Region::Us));
        assert_eq!(Region::of_country("Canada"), Some(Region::Canada));
        assert_eq!(Region::of_country("Japan"), None);
        assert!(Region::Us.is_valid("CA") && !Region::Us.is_valid("ON"));
        assert!(Region::Canada.is_valid("ON") && !Region::Canada.is_valid("CA"));
        assert_eq!(state_of_country("Alaska"), Some("AK"));
        assert_eq!(US_STATES.len(), 50);
        let mut sorted = US_STATES;
        sorted.sort_unstable();
        assert_eq!(sorted, US_STATES);
    }
}
