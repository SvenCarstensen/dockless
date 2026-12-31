//! Validation of user input for Docker resources (containers, networks, images, limits, ports).

/// Validates a Docker container/network name: `[a-zA-Z0-9][a-zA-Z0-9_.-]*`, max 128 ASCII.
pub fn name(s: &str) -> Result<(), String> {
    if s.is_empty() {
        return Err(crate::i18n::tr("Name darf nicht leer sein").into());
    }
    if s.len() > 128 {
        return Err(crate::i18n::tr("Name zu lang (max. 128 Zeichen)").into());
    }
    let mut chars = s.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphanumeric()) {
        return Err(crate::i18n::tr("Name muss mit Buchstabe oder Ziffer beginnen").into());
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')) {
        return Err(crate::i18n::tr("Ungültige Zeichen im Namen").into());
    }
    Ok(())
}

/// Validates a safe Docker image reference, e.g. `alpine:3.22`,
/// `localhost:5000/org/name:tag` or `name@sha256:<64 hex>`.
pub fn image(s: &str) -> Result<(), String> {
    let t = s.trim();
    if t.is_empty() {
        return Err(crate::i18n::tr("Image darf nicht leer sein").into());
    }
    if t.chars().any(char::is_whitespace) {
        return Err(crate::i18n::tr("Leerzeichen im Image nicht erlaubt").into());
    }
    let repo = match t.split_once('@') {
        Some((r, d)) => {
            let hex = d
                .strip_prefix("sha256:")
                .ok_or_else(|| crate::i18n::tr("Digest muss mit sha256: beginnen").to_string())?;
            if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(crate::i18n::tr("Digest muss aus 64 Hexzeichen bestehen").into());
            }
            r
        }
        None => t,
    };
    let last_slash = repo.rfind('/');
    let split = repo
        .rfind(':')
        .filter(|&i| last_slash.is_none_or(|j| i > j));
    let (core, tag) = match split {
        Some(i) => (&repo[..i], Some(&repo[i + 1..])),
        None => (repo, None),
    };
    if core.is_empty() {
        return Err(crate::i18n::tr("Image-Name fehlt").into());
    }
    for comp in core.split('/') {
        if comp.is_empty()
            || !comp.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
            || !comp.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_' | ':')
            })
        {
            return Err(crate::i18n::tr("Ungültiger Image-Name").into());
        }
    }
    if let Some(tag) = tag
        && (tag.is_empty()
            || tag.len() > 128
            || !tag.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            || !tag
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')))
    {
        return Err(crate::i18n::tr("Ungültiges Tag").into());
    }
    Ok(())
}

/// Validates and normalizes CPU and memory limits.
/// CPU: decimal number (comma allowed), 0.01..=256, max 3 decimal places.
/// Memory: integer MiB value 6..=16384, output with suffix `m`.
/// Empty or 0 yields `"0"` (unlimited).
pub fn limits(cpu: &str, memory: &str) -> Result<(String, String), String> {
    Ok((cpu_limit(cpu)?, mem_limit(memory)?))
}

fn cpu_limit(cpu: &str) -> Result<String, String> {
    let t = cpu.trim().replace(',', ".");
    if t.is_empty() {
        return Ok("0".into());
    }
    if t.bytes().any(|b| b == b'-' || b == b'+') {
        return Err(crate::i18n::tr("CPU ungültig").into());
    }
    let frac_len = t.split_once('.').map_or(0, |(_, f)| f.len());
    if frac_len > 3 {
        return Err(crate::i18n::tr("CPU: max. 3 Nachkommastellen").into());
    }
    let v: f64 = t
        .parse()
        .map_err(|_| crate::i18n::tr("CPU ungültig").to_string())?;
    if v == 0.0 {
        return Ok("0".into());
    }
    if !(0.01..=256.0).contains(&v) {
        return Err(crate::i18n::tr("CPU: 0.01-256").into());
    }
    Ok(format!("{v}"))
}

fn mem_limit(memory: &str) -> Result<String, String> {
    let t = memory.trim();
    if t.is_empty() || t == "0" {
        return Ok("0".into());
    }
    if !t.bytes().all(|b| b.is_ascii_digit()) {
        return Err(crate::i18n::tr("Speicher: ganze Zahl in MiB").into());
    }
    let v: u64 = t
        .parse()
        .map_err(|_| crate::i18n::tr("Speicher: ganze Zahl in MiB").to_string())?;
    if !(6..=16384).contains(&v) {
        return Err(crate::i18n::tr("Speicher: 6-16384 MiB").into());
    }
    Ok(format!("{v}m"))
}

/// Validates a port spec: empty (None) or `HostPort:ContainerPort`,
/// both nonzero u16. Binds exclusively to 127.0.0.1.
pub fn port(s: &str) -> Result<Option<String>, String> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let parts: Vec<&str> = t.split(':').collect();
    if parts.len() != 2 {
        return Err(crate::i18n::tr("Portformat: HostPort:ContainerPort").into());
    }
    if !parts[0].bytes().all(|b| b.is_ascii_digit())
        || !parts[1].bytes().all(|b| b.is_ascii_digit())
    {
        return Err(crate::i18n::tr("Ports müssen Zahlen sein").into());
    }
    let h: u16 = parts[0]
        .parse()
        .map_err(|_| crate::i18n::tr("Ungültiger Host-Port").to_string())?;
    let c: u16 = parts[1]
        .parse()
        .map_err(|_| crate::i18n::tr("Ungültiger Container-Port").to_string())?;
    if h == 0 || c == 0 {
        return Err(crate::i18n::tr("Port 0 ist nicht erlaubt").into());
    }
    Ok(Some(format!("127.0.0.1:{h}:{c}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_ok_and_errors() {
        assert!(name("my-app_1.2").is_ok());
        assert!(name("").is_err());
        assert!(name("-x").is_err());
        assert!(name("ä").is_err());
        assert!(name("a".repeat(129).as_str()).is_err());
        assert!(name("a".repeat(128).as_str()).is_ok());
    }

    #[test]
    fn image_ok() {
        assert!(image("alpine").is_ok());
        assert!(image("alpine:3.22").is_ok());
        assert!(image("localhost:5000/org/name:Tag").is_ok());
        assert!(image(&format!("alpine@sha256:{}", "a".repeat(64))).is_ok());
    }

    #[test]
    fn image_errors() {
        assert!(image("").is_err());
        assert!(image("-alpine").is_err());
        assert!(image("al pine").is_err());
        assert!(image("alpine@bad").is_err());
        assert!(image(&format!("alpine@sha256:{}", "a")).is_err());
        assert!(image("UP/repo").is_err());
        assert!(image("a//b").is_err());
        assert!(image("alpine:").is_err());
        assert!(image("alpine;rm").is_err());
    }

    #[test]
    fn limits_ok() {
        assert_eq!(limits("0.5", "512"), Ok(("0.5".into(), "512m".into())));
        assert_eq!(limits("0,25", ""), Ok(("0.25".into(), "0".into())));
        assert_eq!(limits("", "0"), Ok(("0".into(), "0".into())));
        assert_eq!(limits("256", "16384"), Ok(("256".into(), "16384m".into())));
        assert_eq!(limits("1.250", "6"), Ok(("1.25".into(), "6m".into())));
        assert_eq!(limits("0,0", ""), Ok(("0".into(), "0".into())));
    }

    #[test]
    fn limits_errors() {
        assert!(limits("0.001", "512").is_err());
        assert!(limits("0.1234", "512").is_err());
        assert!(limits("300", "512").is_err());
        assert!(limits("-1", "512").is_err());
        assert!(limits("+1", "512").is_err());
        assert!(limits("1.2.3", "512").is_err());
        assert!(limits("0.5", "5").is_err());
        assert!(limits("0.5", "16385").is_err());
        assert!(limits("0.5", "12ab").is_err());
    }

    #[test]
    fn port_ok() {
        assert_eq!(port(""), Ok(None));
        assert_eq!(port("8080:80"), Ok(Some("127.0.0.1:8080:80".into())));
        assert_eq!(port("  80:80  "), Ok(Some("127.0.0.1:80:80".into())));
        assert_eq!(port("65535:1"), Ok(Some("127.0.0.1:65535:1".into())));
    }

    #[test]
    fn port_errors() {
        assert!(port("8080").is_err());
        assert!(port("0.0.0.0:8080:80").is_err());
        assert!(port("0:80").is_err());
        assert!(port("8080:0").is_err());
        assert!(port("70000:80").is_err());
        assert!(port("abc:80").is_err());
        assert!(port("1:2:3:4").is_err());
        assert!(port("+80:80").is_err());
        assert!(port("80:-1").is_err());
        assert!(port("localhost:53:53").is_err());
    }
}
