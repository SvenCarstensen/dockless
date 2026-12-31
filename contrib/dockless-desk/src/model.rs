use serde::Deserialize;
use serde::de::DeserializeOwned;

/// Parses NDJSON lines (docker list with `--format '{{json .}}' --no-trunc`).
/// Skips empty lines, errors report the line number, never the content.
pub fn rows<T: DeserializeOwned>(s: &str) -> Result<Vec<T>, String> {
    let mut out = Vec::new();
    for (i, line) in s.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        match serde_json::from_str::<T>(t) {
            Ok(v) => out.push(v),
            Err(e) => {
                return Err(crate::localized!(
                    "Ungültige Daten in Zeile {}: {}",
                    i + 1,
                    e
                ));
            }
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Container {
    #[serde(rename = "ID")]
    pub id: String,
    #[serde(rename = "Names")]
    pub name: String,
    #[serde(rename = "Image")]
    pub image: String,
    #[serde(rename = "State")]
    pub state: String,
    #[serde(rename = "Status")]
    pub status: String,
    #[serde(rename = "Ports", default)]
    pub ports: String,
    #[serde(rename = "Networks", default)]
    pub networks: String,
    #[serde(rename = "CreatedAt", default)]
    pub created: String,
    #[serde(rename = "Labels", default)]
    pub labels: String,
}

impl Container {
    /// Compose project from the exact label `com.docker.compose.project`.
    pub fn project(&self) -> Option<&str> {
        self.labels
            .split(',')
            .map(str::trim)
            .find_map(|kv| kv.strip_prefix("com.docker.compose.project="))
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Image {
    #[serde(rename = "ID")]
    pub id: String,
    #[serde(rename = "Repository", default)]
    pub repository: String,
    #[serde(rename = "Tag", default)]
    pub tag: String,
    #[serde(rename = "Size", default)]
    pub size: String,
    #[serde(rename = "CreatedAt", default)]
    pub created: String,
}

impl Image {
    /// `repo:tag`, falling back to the ID when repository or tag is missing or `<none>`.
    pub fn reference(&self) -> String {
        let ok = |s: &str| !s.trim().is_empty() && s.trim() != "<none>";
        if ok(&self.repository) && ok(&self.tag) {
            format!("{}:{}", self.repository.trim(), self.tag.trim())
        } else {
            self.id.trim().to_string()
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Volume {
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "Driver", default)]
    pub driver: String,
    #[serde(rename = "Mountpoint", default)]
    pub mountpoint: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Network {
    #[serde(rename = "ID")]
    pub id: String,
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "Driver", default)]
    pub driver: String,
    #[serde(rename = "Scope", default)]
    pub scope: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Info {
    #[serde(rename = "NCPU")]
    pub cpus: u64,
    #[serde(rename = "MemTotal")]
    pub memory: u64,
    #[serde(rename = "ServerVersion", default)]
    pub version: String,
    #[serde(rename = "DockerRootDir", default)]
    pub root: String,
    #[serde(rename = "Driver", default)]
    pub driver: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_container_lines() {
        let line = r#"{"ID":"abc","Names":"web","Image":"nginx:1.25","State":"running","Status":"Up 2m","Ports":"8080->80/tcp","Networks":"bridge","CreatedAt":"2024-01-01 10:00:00 +0000 UTC","Labels":"com.docker.compose.project=demo"}"#;
        let v = rows::<Container>(line).unwrap();
        let c = &v[0];
        assert_eq!(c.id, "abc");
        assert_eq!(c.ports, "8080->80/tcp");
        assert_eq!(c.networks, "bridge");
        assert_eq!(c.project(), Some("demo"));
    }

    #[test]
    fn project_parses_comma_separated_labels() {
        let c = Container {
            labels: "com.docker.compose.project=demo,com.docker.compose.service=web".into(),
            ..Default::default()
        };
        assert_eq!(c.project(), Some("demo"));
        let c = Container {
            labels: "a=b, com.docker.compose.project=demo ,c=d".into(),
            ..Default::default()
        };
        assert_eq!(c.project(), Some("demo"));
        let c = Container {
            labels: "com.docker.compose.service=web".into(),
            ..Default::default()
        };
        assert_eq!(c.project(), None);
    }

    #[test]
    fn image_reference_falls_back_to_id() {
        let mut img = Image {
            id: "sha256:abcd".into(),
            repository: "nginx".into(),
            tag: "1.25".into(),
            ..Default::default()
        };
        assert_eq!(img.reference(), "nginx:1.25");
        img.tag = "<none>".into();
        assert_eq!(img.reference(), "sha256:abcd");
        img.repository = String::new();
        assert_eq!(img.reference(), "sha256:abcd");
    }

    #[test]
    fn missing_optional_fields_are_ok() {
        let n = rows::<Network>(r#"{"ID":"n1","Name":"bridge"}"#).unwrap();
        assert_eq!(n[0].driver, "");
        let v = rows::<Volume>(r#"{"Name":"data"}"#).unwrap();
        assert_eq!(v[0].mountpoint, "");
    }

    #[test]
    fn info_parses_numbers() {
        let v =
            rows::<Info>(r#"{"NCPU":8,"MemTotal":17179869184,"ServerVersion":"24.0.7"}"#).unwrap();
        assert_eq!(v[0].cpus, 8);
        assert_eq!(v[0].memory, 17_179_869_184);
        assert_eq!(v[0].version, "24.0.7");
    }

    #[test]
    fn invalid_line_reports_number_without_content() {
        let err = rows::<Network>("{\"ID\":\"ok\",\"Name\":\"bridge\"}\n{\"Broken\"").unwrap_err();
        assert!(err.contains("Zeile 2"));
        assert!(!err.contains("Broken"));
    }

    #[test]
    fn empty_input_yields_no_rows() {
        assert!(rows::<Image>("   \n\n").unwrap().is_empty());
    }
}
