use serde::Deserialize;

#[derive(Clone, Debug, Default)]
pub struct Stat {
    pub id: String,
    pub cpu: f64,
    pub ram: u64,
    pub limit: u64,
    pub net: String,
    pub io: String,
    pub pids: String,
}

#[derive(Deserialize)]
struct Raw {
    #[serde(rename = "ID", default)]
    id: String,
    #[serde(rename = "CPUPerc", default)]
    cpu: String,
    #[serde(rename = "MemUsage", default)]
    mem: String,
    #[serde(rename = "NetIO", default)]
    net: String,
    #[serde(rename = "BlockIO", default)]
    io: String,
    #[serde(rename = "PIDs", default)]
    pids: String,
}

fn faktor(einheit: &str) -> Option<f64> {
    match einheit {
        "B" => Some(1.0),
        "kB" => Some(1e3),
        "KiB" => Some(1024.0),
        "MB" => Some(1e6),
        "MiB" => Some(1_048_576.0),
        "GB" => Some(1e9),
        "GiB" => Some(1_073_741_824.0),
        "TB" => Some(1e12),
        "TiB" => Some(1_099_511_627_776.0),
        _ => None,
    }
}

fn parse_size(s: &str) -> Option<u64> {
    let s = s.trim();
    if s == "--" {
        return Some(0);
    }
    let idx = s.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',')?;
    let (zahl, einheit) = s.split_at(idx);
    let wert: f64 = zahl.trim().replace(',', ".").parse().ok()?;
    Some((wert * faktor(einheit.trim())?) as u64)
}

fn parse_cpu(s: &str) -> Option<f64> {
    let s = s.trim().trim_end_matches('%').trim();
    if s == "--" {
        return Some(0.0);
    }
    s.replace(',', ".").parse().ok()
}

pub fn parse(s: &str) -> Result<Vec<Stat>, String> {
    let mut out = Vec::new();
    for (i, zeile) in s.lines().enumerate() {
        let zeile = zeile.trim();
        if zeile.is_empty() {
            continue;
        }
        let n = i + 1;
        let raw: Raw = serde_json::from_str(zeile)
            .map_err(|_| crate::localized!("Zeile {n}: ungültiges JSON", n))?;
        let id = raw.id.trim().to_string();
        if id.is_empty() {
            return Err(crate::localized!("Zeile {n}: fehlende ID", n));
        }
        let cpu = parse_cpu(&raw.cpu)
            .ok_or_else(|| crate::localized!("Zeile {n}: ungültige CPU-Angabe", n))?;
        let (r, l) = raw
            .mem
            .split_once('/')
            .ok_or_else(|| crate::localized!("Zeile {n}: ungültige Speicherangabe", n))?;
        let ram = parse_size(r)
            .ok_or_else(|| crate::localized!("Zeile {n}: ungültige Speicherangabe", n))?;
        let limit = parse_size(l)
            .ok_or_else(|| crate::localized!("Zeile {n}: ungültige Speicherangabe", n))?;
        out.push(Stat {
            id,
            cpu,
            ram,
            limit,
            net: raw.net.trim().to_string(),
            io: raw.io.trim().to_string(),
            pids: raw.pids.trim().to_string(),
        });
    }
    Ok(out)
}

pub fn bytes(n: u64) -> String {
    const EINH: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < 4 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{n} B")
    } else {
        format!(
            "{} {}",
            format!("{v:.1}").replace('.', crate::i18n::decimal()),
            EINH[i]
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZEILE: &str = r#"{"ID":"abc123","Name":"app","CPUPerc":"128.73%","MemUsage":"1.75GiB / 4GiB","MemPerc":"43.7%","NetIO":"2.2kB / 2MB","BlockIO":"0B / 0B","PIDs":"13"}"#;

    #[test]
    fn parse_sample() {
        let v = parse(ZEILE).unwrap();
        assert_eq!(v.len(), 1);
        let s = &v[0];
        assert_eq!(s.id, "abc123");
        assert!((s.cpu - 128.73).abs() < 1e-9);
        assert_eq!(s.ram, 1_879_048_192);
        assert_eq!(s.limit, 4_294_967_296);
        assert_eq!(s.net, "2.2kB / 2MB");
        assert_eq!(s.io, "0B / 0B");
        assert_eq!(s.pids, "13");
    }

    #[test]
    fn leere_und_striche() {
        assert!(parse("{kein json").is_err());
        let v = parse(
            r#"{"ID":"x","CPUPerc":"--","MemUsage":"-- / --","NetIO":"--","BlockIO":"--","PIDs":"--"}"#,
        )
        .unwrap();
        let s = &v[0];
        assert_eq!(s.cpu, 0.0);
        assert_eq!((s.ram, s.limit), (0, 0));
        assert_eq!(s.pids, "--");
    }

    #[test]
    fn bytes_tests() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(1536), "1,5 KiB");
        assert_eq!(bytes(2_147_483_648), "2,0 GiB");
    }
}
