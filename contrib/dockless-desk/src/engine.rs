use crate::{
    actions::Action,
    cli::{docker, logs},
    details::{self, Details},
    model::*,
    stats::{self, Stat},
};
use eframe::egui::Context;
use std::{sync::mpsc::Sender, thread};

#[derive(Default)]
pub struct Snapshot {
    pub info: Info,
    pub containers: Vec<Container>,
    pub images: Vec<Image>,
    pub volumes: Vec<Volume>,
    pub networks: Vec<Network>,
    pub stats: Vec<Stat>,
    pub stats_error: Option<String>,
}
impl Snapshot {
    pub fn running(&self) -> usize {
        self.containers
            .iter()
            .filter(|c| c.state == "running")
            .count()
    }
    pub fn metric(&self, id: &str) -> Option<&Stat> {
        self.stats.iter().find(|s| s.id == id)
    }
    pub fn totals(&self) -> (f32, u64) {
        (
            self.stats.iter().map(|s| s.cpu as f32).sum::<f32>() / self.info.cpus.max(1) as f32,
            self.stats.iter().map(|s| s.ram).sum(),
        )
    }
    pub fn valid_stats(&self) -> bool {
        self.stats_error.is_none() && (self.running() == 0 || !self.stats.is_empty())
    }
}
pub enum Event {
    Loaded(Result<Box<Snapshot>, String>),
    Done(Result<&'static str, String>),
    Detail(String, Result<Box<Details>, String>),
    Logs(String, Result<String, String>),
}
#[derive(Clone)]
pub struct Worker {
    pub tx: Sender<Event>,
    pub ctx: Context,
}
const JSON: &str = "{{json .}}";
fn fetch() -> Result<Box<Snapshot>, String> {
    let info: Info = serde_json::from_str(&docker(&["info", "--format", JSON], 10)?)
        .map_err(|e| crate::localized!("Dienstinformationen sind unlesbar. {e}", e))?;
    if info.driver != "dockless" {
        return Err(crate::i18n::tr("Der lokale Socket gehört nicht zu Dockless.").into());
    }
    let mut containers: Vec<Container> =
        rows(&docker(&["ps", "-a", "--no-trunc", "--format", JSON], 12)?)?;
    containers.sort_by_cached_key(|c| (c.state != "running", c.name.to_lowercase()));
    let has_running = containers.iter().any(|c| c.state == "running");
    thread::scope(|s| {
        let stat = s.spawn(move || {
            if has_running {
                docker(
                    &["stats", "--no-stream", "--no-trunc", "--format", JSON],
                    15,
                )
                .and_then(|v| stats::parse(&v))
            } else {
                Ok(Vec::new())
            }
        });
        let images = rows(&docker(
            &["image", "ls", "--no-trunc", "--format", JSON],
            12,
        )?)?;
        let volumes = rows(&docker(&["volume", "ls", "--format", JSON], 10)?)?;
        let networks = rows(&docker(
            &["network", "ls", "--no-trunc", "--format", JSON],
            10,
        )?)?;
        let sample = stat
            .join()
            .map_err(|_| crate::i18n::tr("Messung abgebrochen"))?;
        let stats_error = sample.as_ref().err().cloned();
        Ok(Box::new(Snapshot {
            info,
            containers,
            images,
            volumes,
            networks,
            stats: sample.unwrap_or_default(),
            stats_error,
        }))
    })
}
impl Worker {
    fn send(&self, task: impl FnOnce() -> Event + Send + 'static) {
        let w = self.clone();
        thread::spawn(move || {
            let r = task();
            if w.tx.send(r).is_ok() {
                w.ctx.request_repaint();
            }
        });
    }
    pub fn refresh(&self) {
        self.send(|| Event::Loaded(fetch()));
    }
    pub fn execute(&self, action: Action) {
        self.send(move || {
            Event::Done(action.args().and_then(|args| {
                let args = args.iter().map(String::as_str).collect::<Vec<_>>();
                docker(&args, action.timeout()).map(|_| match action {
                    Action::Run { .. } => "Container erstellt",
                    Action::Pull(_) => "Image geladen",
                    Action::Limits { .. } => "Ressourcen aktualisiert",
                    Action::NewVolume(_) => "Volume angelegt",
                    Action::NewNetwork(_) => "Netzwerk angelegt",
                    Action::Start(_) => "Container gestartet",
                    Action::Stop(_) => "Container gestoppt",
                    Action::Restart(_) => "Container neu gestartet",
                    Action::Pause(_) => "Container pausiert",
                    Action::Resume(_) => "Container fortgesetzt",
                    _ => "Entfernt",
                })
            }))
        });
    }
    pub fn inspect(&self, id: String) {
        self.send(move || {
            let result = docker(&["container", "inspect", "--format", JSON, "--", &id], 12)
                .and_then(|v| details::parse(&v))
                .map(Box::new);
            Event::Detail(id, result)
        });
    }
    pub fn logs(&self, id: String) {
        self.send(move || {
            let result = logs(&id);
            Event::Logs(id, result)
        });
    }
}

#[cfg(test)]
mod local_tests {
    use super::*;

    struct Probe(String);
    impl Drop for Probe {
        fn drop(&mut self) {
            if let Err(e) = docker(&["rm", "-f", "--", &self.0], 30) {
                eprintln!(
                    "Der Testcontainer {} konnte nicht entfernt werden. {e}",
                    self.0
                );
            }
        }
    }

    #[test]
    #[ignore = "benötigt den lokalen Dockless-Dienst und alpine:3.22"]
    fn live_limits() {
        assert_eq!(
            docker(&["info", "--format", "{{.Driver}}"], 10)
                .unwrap()
                .trim(),
            "dockless"
        );
        let id = docker(
            &[
                "run",
                "--pull=never",
                "-d",
                "--label",
                "de.dockless.desk.test=limits",
                "--cpus=0.25",
                "--memory=128m",
                "alpine:3.22",
                "sh",
                "-c",
                "echo ready; exec sleep 90",
            ],
            30,
        )
        .unwrap();
        let id = id.trim();
        assert!(id.len() == 64 && id.bytes().all(|c| c.is_ascii_hexdigit()));
        let probe = Probe(id.to_owned());
        check_probe(&probe.0);
        let id = probe.0.clone();
        drop(probe);
        assert!(docker(&["container", "inspect", "--", &id], 10).is_err());
    }

    fn check_probe(id: &str) {
        let inspect = || {
            let json = docker(&["container", "inspect", "--format", JSON, "--", id], 10).unwrap();
            details::parse(&json).unwrap()
        };
        let initial = inspect();
        assert_eq!((initial.cpus, initial.memory), (0.25, 128 * 1024 * 1024));
        let snapshot = fetch().unwrap();
        assert_eq!(snapshot.info.driver, "dockless");
        assert!(snapshot.containers.iter().any(|c| c.id == id));
        assert!(snapshot.metric(id).is_some());
        assert!(logs(id).unwrap().contains("ready"));
        let update = Action::Limits {
            id: id.into(),
            cpu: "0,5".into(),
            ram: "256".into(),
        };
        let owned = update.args().unwrap();
        let args: Vec<&str> = owned.iter().map(String::as_str).collect();
        docker(&args, update.timeout()).unwrap();
        let updated = inspect();
        assert_eq!((updated.cpus, updated.memory), (0.5, 256 * 1024 * 1024));
        let limits = docker(
            &[
                "exec",
                id,
                "cat",
                "/sys/fs/cgroup/cpu.max",
                "/sys/fs/cgroup/memory.max",
            ],
            10,
        )
        .unwrap();
        assert_eq!(limits.trim(), "50000 100000\n268435456");
    }
}
