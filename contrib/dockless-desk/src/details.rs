//! Details panel: parsing the `docker container inspect --format '{{json .}}'` output.

use serde_json::Value;

#[derive(Debug, Default, Clone)]
pub struct Details {
    pub memory: u64,
    pub cpus: f64,
    pub oom: bool,
    pub restart: String,
    pub mounts: Vec<String>,
    pub ports: Vec<String>,
    pub networks: Vec<String>,
    pub started: String,
    pub created: String,
    pub exit: i64,
    pub platform: String,
}

/// Safely read a string field: empty or missing yields an empty string.
fn txt(v: &Value) -> String {
    match v.as_str() {
        Some(t) if !t.is_empty() => t.to_string(),
        _ => String::new(),
    }
}

/// Compact ISO timestamp: drop fractional seconds, empty becomes "-".
fn compact_ts(raw: &str) -> String {
    if raw.is_empty() {
        return "-".to_string();
    }
    match raw.find('.') {
        Some(i) => {
            let mut t = raw[..i].to_string();
            if raw.ends_with('Z') {
                t.push('Z');
            }
            t
        }
        None => raw.to_string(),
    }
}

pub fn parse(s: &str) -> Result<Details, String> {
    let v: Value =
        serde_json::from_str(s.trim()).map_err(|e| crate::localized!("JSON-Fehler: {e}", e))?;
    if !v.is_object() {
        return Err(
            crate::i18n::tr("Erwartet ein einzelnes JSON-Objekt der Inspect-Ausgabe.").to_string(),
        );
    }

    // CPU only from HostConfig: NanoCpus, otherwise CpuQuota/CpuPeriod
    // (missing period means Docker default 100000).
    let nano = v["HostConfig"]["NanoCpus"].as_u64().unwrap_or(0);
    let cpus = if nano > 0 {
        nano as f64 / 1_000_000_000.0
    } else {
        let quota = v["HostConfig"]["CpuQuota"].as_u64().unwrap_or(0);
        if quota == 0 {
            0.0
        } else {
            let period = match v["HostConfig"]["CpuPeriod"].as_u64() {
                Some(p) if p > 0 => p,
                _ => 100_000,
            };
            quota as f64 / period as f64
        }
    };

    let mut mounts = Vec::new();
    if let Some(list) = v["Mounts"].as_array() {
        for m in list {
            let mut src = txt(&m["Source"]);
            if src.is_empty() {
                src = txt(&m["Name"]);
            }
            if src.is_empty() {
                src = "-".to_string();
            }
            let dst = txt(&m["Destination"]);
            let line = if dst.is_empty() {
                src
            } else {
                format!("{src} → {dst}")
            };
            if m["RW"].as_bool() == Some(true) {
                mounts.push(line);
            } else {
                mounts.push(format!("{line} (ro)"));
            }
        }
    }

    // (host IP, host port numeric, host port as text, containerPort/proto)
    let mut ports: Vec<(String, u64, String, String)> = Vec::new();
    if let Some(map) = v["NetworkSettings"]["Ports"].as_object() {
        for (key, val) in map {
            if let Some(entries) = val.as_array() {
                for e in entries {
                    let ip = txt(&e["HostIp"]);
                    let hp = txt(&e["HostPort"]);
                    let num: u64 = hp.parse().unwrap_or(0);
                    ports.push((ip, num, hp, key.clone()));
                }
            }
        }
    }
    ports.sort();
    let ports = ports
        .into_iter()
        .map(|(ip, _, hp, key)| {
            if ip.is_empty() {
                format!("{hp} → {key}")
            } else {
                format!("{ip}:{hp} → {key}")
            }
        })
        .collect();

    let mut networks = Vec::new();
    if let Some(map) = v["NetworkSettings"]["Networks"].as_object() {
        for (name, n) in map {
            let ip = txt(&n["IPAddress"]);
            if ip.is_empty() {
                networks.push(name.clone());
            } else {
                networks.push(format!("{name} ({ip})"));
            }
        }
    }

    let mut restart = txt(&v["HostConfig"]["RestartPolicy"]["Name"]);
    if restart.is_empty() {
        restart = "no".to_string();
    }

    let mut platform = txt(&v["Platform"]);
    if platform.is_empty() {
        platform = "-".to_string();
    }

    Ok(Details {
        memory: v["HostConfig"]["Memory"].as_u64().unwrap_or(0),
        cpus,
        oom: v["State"]["OOMKilled"].as_bool().unwrap_or(false),
        restart,
        mounts,
        ports,
        networks,
        started: compact_ts(&txt(&v["State"]["StartedAt"])),
        created: compact_ts(&txt(&v["Created"])),
        exit: v["State"]["ExitCode"].as_i64().unwrap_or(0),
        platform,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Realistic inspect output (trimmed to relevant fields).
    const SAMPLE: &str = r#"{
      "Id": "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2",
      "Created": "2024-05-01T10:20:30.123456789Z",
      "Path": "/bin/sh",
      "Args": ["-c", "sleep 30"],
      "Platform": "linux/amd64",
      "State": {
        "Status": "exited",
        "Running": false,
        "Paused": false,
        "Restarting": false,
        "OOMKilled": true,
        "Dead": false,
        "Pid": 0,
        "ExitCode": 2,
        "Error": "",
        "StartedAt": "2024-05-01T11:00:00.512345678Z",
        "FinishedAt": "2024-05-01T11:05:00Z"
      },
      "HostConfig": {
        "Memory": 536870912,
        "NanoCpus": 1500000000,
        "CpuPeriod": 0,
        "CpuQuota": 0,
        "RestartPolicy": {"Name": "always"}
      },
      "Mounts": [
        {"Type": "bind", "Source": "/host/data", "Destination": "/data", "RW": false},
        {"Type": "volume", "Name": "vol1", "Destination": "/cfg", "RW": true}
      ],
      "NetworkSettings": {
        "Ports": {
          "80/tcp": [{"HostIp": "0.0.0.0", "HostPort": "8080"},
                     {"HostIp": "::", "HostPort": "80"}],
          "53/udp": [{"HostIp": "127.0.0.1", "HostPort": "53"}]
        },
        "Networks": {"bridge": {"IPAddress": "172.17.0.2"}}
      }
    }"#;

    #[test]
    fn parses_full_object() {
        let d = parse(SAMPLE).unwrap();
        assert_eq!(d.memory, 536870912);
        assert!((d.cpus - 1.5).abs() < 1e-9);
        assert!(d.oom);
        assert_eq!(d.restart, "always");
        assert_eq!(d.mounts, vec!["/host/data → /data (ro)", "vol1 → /cfg"]);
        assert_eq!(
            d.ports,
            vec![
                "0.0.0.0:8080 → 80/tcp",
                "127.0.0.1:53 → 53/udp",
                ":::80 → 80/tcp"
            ]
        );
        assert_eq!(d.networks, vec!["bridge (172.17.0.2)"]);
        assert_eq!(d.started, "2024-05-01T11:00:00Z");
        assert_eq!(d.created, "2024-05-01T10:20:30Z");
        assert_eq!(d.exit, 2);
        assert_eq!(d.platform, "linux/amd64");
    }

    #[test]
    fn nanocpus_comes_only_from_hostconfig() {
        // Top-level NanoCpus (absent from real inspect output) may be ignored.
        let d = parse(
            r#"{"NanoCpus": 9999999999,
                "HostConfig": {"NanoCpus": 1500000000}}"#,
        )
        .unwrap();
        assert!((d.cpus - 1.5).abs() < 1e-9);
    }

    #[test]
    fn handles_missing_and_null() {
        let d = parse(
            r#"{"State": {"ExitCode": null, "StartedAt": null},
                "HostConfig": {"CpuQuota": 200000}}"#,
        )
        .unwrap();
        assert_eq!(d.memory, 0);
        assert!((d.cpus - 2.0).abs() < 1e-9);
        assert!(!d.oom);
        assert_eq!(d.restart, "no");
        assert!(d.mounts.is_empty() && d.ports.is_empty() && d.networks.is_empty());
        assert_eq!(d.started, "-");
        assert_eq!(d.created, "-");
        assert_eq!(d.exit, 0);
        assert_eq!(d.platform, "-");
    }

    #[test]
    fn rejects_non_object() {
        assert!(parse("[]").is_err());
        assert!(parse("kein json").is_err());
    }
}
