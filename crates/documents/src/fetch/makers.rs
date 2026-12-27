//! What is known of single makers and sellers: who gives nothing to programs, and where documents went whose old
//! address is in KiCad's libraries. Asked on 2026-12-27, each address once or twice, under our own name. How that was
//! measured is in `docs/DATASHEETS.md`.

use url::Url;

use super::{BY_HAND, address};

/// Servers whose terms forbid programs, though their `robots.txt` doesn't. They are never asked.
///
/// Farnell, Terms of Access, 6 (4): no "automated or manual procedure, including any robot, spider, other automatic
/// device" to "copy any of the web pages or content" (<https://www.farnell.com/terms/>).
const FORBIDDEN: [&str; 1] = ["www.farnell.com"];

/// Servers that gave nothing to a program. They are asked all the same, as they may change their minds. This is only for
/// whoever chooses between parts and wants to read about the one they take.
const REFUSING: [&str; 23] = [
    "abracon.com",
    "advanced-monolithic.com",
    "analog.com",
    "assets.nexperia.com",
    "datasheets.maximintegrated.com",
    "epson.biz",
    "ftdichip.com",
    "infocenter.nordicsemi.com",
    "invensense.com",
    "invensense.tdk.com",
    "issi.com",
    "littelfuse.com",
    "microcrystal.com",
    "nxp.com",
    "product.tdk.com",
    "semtech.my.salesforce.com",
    "silabs.com",
    "soselectronic.cz",
    "st.com",
    "torexsemi.com",
    "we-online.com",
    "winbond.com",
    "wizwiki.net",
];

/// Why a server isn't asked at all.
pub(super) fn forbids(url: &Url) -> Option<String> {
    let host = url.host_str()?;
    FORBIDDEN
        .contains(&host)
        .then(|| format!("The terms of {host} forbid programs. {BY_HAND}"))
}

/// Whether the server of an address is known to give nothing to programs, so that a person has to get the document.
pub fn refuses(address: &str) -> bool {
    let Some(host) = super::host(address) else {
        return false;
    };
    let is_it = |known: &&str| {
        host.strip_suffix(*known)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    };
    FORBIDDEN.iter().chain(&REFUSING).any(is_it)
}

/// Where a document is now, for old addresses that still stand in KiCad's libraries.
pub(super) fn new_address(old: &Url) -> Option<Url> {
    let path = old.path();
    let file = path.rsplit('/').next()?;
    let new = match old.host_str()? {
        // The old address sends on to this one.
        "www.onsemi.com" if path.starts_with("/pub/") || path.starts_with("/pub_link/") => {
            format!("https://www.onsemi.com/pdf/datasheet/{}", file.to_lowercase())
        }
        "www.st.com" if path.starts_with("/content/ccc/") => {
            let number = file.strip_prefix("en.").unwrap_or(file).to_lowercase();
            format!("https://www.st.com/resource/en/datasheet/{number}")
        }
        "sensirion.com" | "www.sensirion.com" => match &*sensirion_family(file)? {
            "sht3x" => "https://sensirion.com/file/datasheet_sht3x_digital".to_owned(),
            family => format!("https://sensirion.com/resource/datasheet/{family}"),
        },
        // Its `robots.txt` closes the folder that the libraries name, and leaves open the one its own pages link to.
        "diodes.com" | "www.diodes.com" => match path.strip_suffix(file)? {
            "/assets/Datasheets/" | "/datasheets/" | "/_files/datasheets/" => {
                format!("https://www.diodes.com/datasheet/download/{file}")
            }
            _ => return None,
        },
        "www.sitime.com" if path.starts_with("/support/resource-library/datasheets/") => {
            format!("https://www.sitime.com/datasheet/{}", file.strip_suffix("-datasheet")?)
        }
        "datasheets.maximintegrated.com" => {
            format!("https://www.analog.com/media/en/technical-documentation/data-sheets/{file}")
        }
        _ => return None,
    };
    address::read(&new).ok()
}

/// The family that a file of Sensirion is about, such as `sht4x` for `Datasheet_SHT4x.pdf` and `scd4x` for one of the
/// SCD40. Each has one datasheet.
fn sensirion_family(file: &str) -> Option<String> {
    let words = file.split(|c: char| !c.is_ascii_alphanumeric());
    let family = |word: &str| {
        let (letters, rest) = word.split_at_checked(3)?;
        let mut rest = rest.chars();
        let (first, last) = (rest.next()?, rest.next()?);
        let is_one = letters.chars().all(|c| c.is_ascii_uppercase()) && first.is_ascii_digit();
        let is_end = rest.next().is_none() && (last.is_ascii_digit() || last == 'x');
        (is_one && is_end).then(|| format!("{}{first}x", letters.to_lowercase()))
    };
    words.into_iter().find_map(family)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_addresses_lead_to_the_new_ones() {
        let new = |old| new_address(&address::read(old).unwrap()).map(String::from);
        for (old, now) in [
            (
                "http://www.onsemi.com/pub_link/Collateral/NCP1117-D.PDF",
                "https://www.onsemi.com/pdf/datasheet/ncp1117-d.pdf",
            ),
            (
                "http://www.st.com/content/ccc/resource/x/CD00000444.pdf/jcr:content/translations/en.CD00000444.pdf",
                "https://www.st.com/resource/en/datasheet/cd00000444.pdf",
            ),
            (
                "https://sensirion.com/media/documents/33FD6951/624C4357/Datasheet_SHT4x.pdf",
                "https://sensirion.com/resource/datasheet/sht4x",
            ),
            (
                "https://sensirion.com/media/documents/E0F04247/631EF271/CD_DS_SCD40_SCD41_Datasheet_D1.pdf",
                "https://sensirion.com/resource/datasheet/scd4x",
            ),
            (
                "https://www.sensirion.com/fileadmin/Sensirion_Humidity_Sensors_SHT3x_Datasheet_digital.pdf",
                "https://sensirion.com/file/datasheet_sht3x_digital",
            ),
            (
                "http://www.diodes.com/datasheets/AP2112.pdf",
                "https://www.diodes.com/datasheet/download/AP2112.pdf",
            ),
            (
                "https://www.sitime.com/support/resource-library/datasheets/sit8008-datasheet",
                "https://www.sitime.com/datasheet/sit8008",
            ),
        ] {
            assert_eq!(new(old).as_deref(), Some(now));
        }
        for other in [
            "https://www.ti.com/lit/ds/symlink/tps54202.pdf",
            "https://www.st.com/resource/en/datasheet/l78.pdf",
            "https://www.diodes.com/datasheet/download/AP2112.pdf",
            // The one for cars is another document.
            "https://www.sensirion.com/Sensirion_Humidity_Sensors_SHT3xA_Datasheet.pdf",
        ] {
            assert_eq!(new(other), None, "{other}");
        }
    }

    #[test]
    fn makers_that_refuse_are_known_by_the_end_of_their_name() {
        assert!(refuses("http://www.littelfuse.com/media/a.pdf") && refuses("https://www.farnell.com/a.pdf"));
        assert!(!refuses("https://www.ti.com/a.pdf") && !refuses("https://notlittelfuse.com/a.pdf") && !refuses("~"));
        let farnell = address::read("https://www.farnell.com/datasheets/1.pdf").unwrap();
        assert!(
            forbids(&farnell)
                .unwrap()
                .starts_with("The terms of www.farnell.com forbid programs.")
        );
    }
}
