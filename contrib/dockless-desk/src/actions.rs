//! Actions for Docker CLI invocations (arguments only, no executable/shell layer).

use crate::validation::{image, limits, name, port};

/// All executable actions of the app.
#[derive(Clone, Debug)]
pub enum Action {
    Start(String),
    Stop(String),
    Restart(String),
    Pause(String),
    Resume(String),
    Remove(String),
    Pull(String),
    RemoveImage(String),
    NewVolume(String),
    RemoveVolume(String),
    NewNetwork(String),
    RemoveNetwork(String),
    Limits {
        id: String,
        cpu: String,
        ram: String,
    },
    Run {
        image: String,
        name: String,
        port: String,
        cpu: String,
        ram: String,
    },
}

/// Validates 12-64 lowercase hex digits (container/image/network ID).
fn ist_id(s: &str) -> bool {
    (12..=64).contains(&s.len()) && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Validates exactly 64 lowercase hex digits (full image ID).
fn ist_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn pruef_id(s: &str, art: &str) -> Result<(), String> {
    if ist_id(s) {
        Ok(())
    } else {
        Err(crate::localized!(
            "Ungültige {art}-ID: 12-64 hexadezimale Kleinbuchstaben erforderlich",
            art
        ))
    }
}

fn pruef_builtin(n: &str) -> Result<(), String> {
    if matches!(n, "bridge" | "host" | "none") {
        Err(crate::localized!(
            "Integriertes Netzwerk „{n}“ ist nicht erlaubt",
            n
        ))
    } else {
        Ok(())
    }
}

impl Action {
    /// Docker CLI arguments (without executable/context/shell).
    pub fn args(&self) -> Result<Vec<String>, String> {
        Ok(match self {
            Action::Start(i) => {
                pruef_id(i, crate::i18n::tr("Container"))?;
                vec!["start".into(), i.clone()]
            }
            Action::Stop(i) => {
                pruef_id(i, crate::i18n::tr("Container"))?;
                vec!["stop".into(), "-t".into(), "10".into(), i.clone()]
            }
            Action::Restart(i) => {
                pruef_id(i, crate::i18n::tr("Container"))?;
                vec!["restart".into(), "-t".into(), "10".into(), i.clone()]
            }
            Action::Pause(i) => {
                pruef_id(i, crate::i18n::tr("Container"))?;
                vec!["pause".into(), i.clone()]
            }
            Action::Resume(i) => {
                pruef_id(i, crate::i18n::tr("Container"))?;
                vec!["unpause".into(), i.clone()]
            }
            // Container must be stopped (checked by caller), no -f.
            Action::Remove(i) => {
                pruef_id(i, crate::i18n::tr("Container"))?;
                vec!["rm".into(), i.clone()]
            }
            Action::Pull(img) => {
                image(img)?;
                vec!["pull".into(), img.clone()]
            }
            // Removes by repo:tag or full sha256: ID, never with -f.
            Action::RemoveImage(r) => {
                if let Some(hex) = r.strip_prefix("sha256:") {
                    if ist_sha256(hex) {
                        vec!["rmi".into(), r.clone()]
                    } else {
                        return Err(
                            crate::i18n::tr("Ungültige Image-ID nach „sha256:“: genau 64 hexadezimale Kleinbuchstaben erforderlich")
                                .into()
                        );
                    }
                } else {
                    image(r)?;
                    vec!["rmi".into(), r.clone()]
                }
            }
            Action::NewVolume(n) => {
                name(n)?;
                vec!["volume".into(), "create".into(), n.clone()]
            }
            Action::RemoveVolume(n) => {
                name(n)?;
                vec!["volume".into(), "rm".into(), n.clone()]
            }
            Action::NewNetwork(n) => {
                name(n)?;
                pruef_builtin(n)?;
                vec!["network".into(), "create".into(), n.clone()]
            }
            Action::RemoveNetwork(i) => {
                pruef_id(i, crate::i18n::tr("Netzwerk"))?;
                vec!["network".into(), "rm".into(), i.clone()]
            }
            Action::Limits { id, cpu, ram } => {
                let c_eingabe = cpu.trim();
                let m_eingabe = ram.trim();
                if c_eingabe.is_empty() && m_eingabe.is_empty() {
                    return Err(crate::i18n::tr("Keine Grenzen angegeben").into());
                }
                // Empty inputs stay unchanged (placeholder "0" for limits()).
                let (c, m) = limits(
                    if c_eingabe.is_empty() { "0" } else { c_eingabe },
                    if m_eingabe.is_empty() { "0" } else { m_eingabe },
                )?;
                let mut v: Vec<String> = vec!["update".into()];
                if !c_eingabe.is_empty() {
                    if c == "0" {
                        // Explicit "0" lifts an existing CPU limit.
                        v.extend(["--cpu-quota".into(), "-1".into()]);
                    } else {
                        v.extend(["--cpus".into(), c]);
                    }
                }
                if !m_eingabe.is_empty() && m != "0" {
                    v.extend(["--memory".into(), m]);
                }
                if v.len() == 1 {
                    return Err(crate::i18n::tr("Keine Grenzen angegeben").into());
                }
                pruef_id(id, crate::i18n::tr("Container"))?;
                v.push(id.clone());
                v
            }
            Action::Run {
                image: img,
                name: n,
                port: p,
                cpu,
                ram,
            } => {
                image(img)?;
                // Empty input or "0" means unlimited and is omitted.
                let (c, m) = limits(
                    if cpu.trim().is_empty() {
                        "0"
                    } else {
                        cpu.trim()
                    },
                    if ram.trim().is_empty() {
                        "0"
                    } else {
                        ram.trim()
                    },
                )?;
                let mut v: Vec<String> = vec!["run".into(), "-d".into()];
                if !n.trim().is_empty() {
                    name(n)?;
                    v.extend(["--name".into(), n.clone()]);
                }
                if !p.trim().is_empty()
                    && let Some(mapping) = port(p)?
                {
                    v.extend(["-p".into(), mapping]);
                }
                if c != "0" {
                    v.extend(["--cpus".into(), c]);
                }
                if m != "0" {
                    v.extend(["--memory".into(), m]);
                }
                v.push(img.clone());
                v
            }
        })
    }

    /// Timeout in seconds: pull/run 600, otherwise 40.
    pub fn timeout(&self) -> u64 {
        match self {
            Action::Pull(_) | Action::Run { .. } => 600,
            _ => 40,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "a1b2c3d4e5f6";

    #[test]
    fn start_args_reihenfolge() {
        assert_eq!(Action::Start(ID.into()).args().unwrap(), vec!["start", ID]);
    }

    #[test]
    fn stop_timeout_vor_id() {
        assert_eq!(
            Action::Stop(ID.into()).args().unwrap(),
            vec!["stop", "-t", "10", ID]
        );
    }

    #[test]
    fn remove_ohne_force() {
        let a = Action::Remove(ID.into()).args().unwrap();
        assert!(!a.iter().any(|x| x == "-f" || x == "--force"));
    }

    #[test]
    fn ids_ablehnen_injektion() {
        let lang = "a".repeat(65);
        for schlecht in [
            "ABCDEF123456",
            "abc",
            "abc;rm",
            "abc def12345",
            lang.as_str(),
        ] {
            assert!(Action::Start(schlecht.into()).args().is_err(), "{schlecht}");
        }
    }

    #[test]
    fn pull_ablehnt_injektion() {
        assert!(Action::Pull("nginx; rm -rf /".into()).args().is_err());
    }

    #[test]
    fn remove_image_repo_tag() {
        assert_eq!(
            Action::RemoveImage("nginx:latest".into()).args().unwrap(),
            vec!["rmi", "nginx:latest"]
        );
    }

    #[test]
    fn remove_image_sha256_ok() {
        let sha = format!("sha256:{}", "a".repeat(64));
        assert_eq!(
            Action::RemoveImage(sha.clone()).args().unwrap(),
            vec!["rmi".to_string(), sha]
        );
    }

    #[test]
    fn remove_image_sha256_ablehnen() {
        assert!(
            Action::RemoveImage(format!("sha256:{}", "a".repeat(63)))
                .args()
                .is_err()
        );
        assert!(
            Action::RemoveImage(format!("sha256:{}", "A".repeat(64)))
                .args()
                .is_err()
        );
        assert!(Action::RemoveImage("sha256:;rm".into()).args().is_err());
    }

    #[test]
    fn remove_image_repo_ablehnen() {
        assert!(Action::RemoveImage("nginx; rm".into()).args().is_err());
    }

    #[test]
    fn run_reihenfolge_mit_optionen() {
        let a = Action::Run {
            image: "nginx".into(),
            name: "web".into(),
            port: "8080:80".into(),
            cpu: "0.5".into(),
            ram: "128".into(),
        }
        .args()
        .unwrap();
        assert_eq!(
            a,
            vec![
                "run",
                "-d",
                "--name",
                "web",
                "-p",
                "127.0.0.1:8080:80",
                "--cpus",
                "0.5",
                "--memory",
                "128m",
                "nginx"
            ]
        );
    }

    #[test]
    fn run_minimal_nur_image() {
        let a = Action::Run {
            image: "nginx".into(),
            name: String::new(),
            port: String::new(),
            cpu: String::new(),
            ram: String::new(),
        }
        .args()
        .unwrap();
        assert_eq!(a, vec!["run", "-d", "nginx"]);
    }

    #[test]
    fn run_null_grenzen_weglassen() {
        let a = Action::Run {
            image: "nginx".into(),
            name: String::new(),
            port: String::new(),
            cpu: "0".into(),
            ram: "0".into(),
        }
        .args()
        .unwrap();
        assert_eq!(a, vec!["run", "-d", "nginx"]);
    }

    #[test]
    fn run_port_ablehnt_injektion() {
        let a = Action::Run {
            image: "nginx".into(),
            name: String::new(),
            port: "8080:80;rm".into(),
            cpu: String::new(),
            ram: String::new(),
        };
        assert!(a.args().is_err());
    }

    #[test]
    fn limits_args_reihenfolge() {
        let a = Action::Limits {
            id: ID.into(),
            cpu: "0.5".into(),
            ram: "128".into(),
        }
        .args()
        .unwrap();
        assert_eq!(a, vec!["update", "--cpus", "0.5", "--memory", "128m", ID]);
    }

    #[test]
    fn limits_cpu_null_hebt_limit_auf() {
        let a = Action::Limits {
            id: ID.into(),
            cpu: "0".into(),
            ram: "0".into(),
        }
        .args()
        .unwrap();
        assert_eq!(a, vec!["update", "--cpu-quota", "-1", ID]);
    }

    #[test]
    fn limits_leer_laesst_unveraendert() {
        let a = Action::Limits {
            id: ID.into(),
            cpu: String::new(),
            ram: "128".into(),
        }
        .args()
        .unwrap();
        assert_eq!(a, vec!["update", "--memory", "128m", ID]);
        let b = Action::Limits {
            id: ID.into(),
            cpu: "0.5".into(),
            ram: String::new(),
        }
        .args()
        .unwrap();
        assert_eq!(b, vec!["update", "--cpus", "0.5", ID]);
    }

    #[test]
    fn limits_leer_leer_ablehnen() {
        assert!(
            Action::Limits {
                id: ID.into(),
                cpu: String::new(),
                ram: String::new()
            }
            .args()
            .is_err()
        );
        assert!(
            Action::Limits {
                id: ID.into(),
                cpu: "  ".into(),
                ram: "0".into()
            }
            .args()
            .is_err()
        );
    }

    #[test]
    fn builtin_netzwerk_ablehnen() {
        assert!(Action::NewNetwork("bridge".into()).args().is_err());
    }

    #[test]
    fn timeouts() {
        assert_eq!(Action::Pull("nginx".into()).timeout(), 600);
        assert_eq!(Action::Start(ID.into()).timeout(), 40);
    }
}
