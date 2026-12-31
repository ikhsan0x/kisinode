//! How busy the machine is, from `/proc` and the file system. Only Linux tells.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Machine {
    /// Percent of all processors since the previous look.
    cpu: Option<f64>,
    cores: usize,
    memory_used: u64,
    memory_total: u64,
    disk_used: u64,
    disk_total: u64,
    node_memory: u64,
    /// Seconds since the machine started.
    uptime: u64,
}

/// Time that the processors have spent, in ticks since the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cpu {
    busy: u64,
    total: u64,
}

pub struct Sampler {
    /// Where the data of the node is, which names the disk.
    dir: PathBuf,
    previous: Option<Cpu>,
}

impl Sampler {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            previous: read("/proc/stat", parse_cpu),
        }
    }

    /// `None` where unknown.
    pub fn sample(&mut self) -> Option<Machine> {
        let now = read("/proc/stat", parse_cpu);
        let cpu = self.previous.zip(now).and_then(|(a, b)| percent(a, b));
        self.previous = now;
        let (memory_total, available) = read("/proc/meminfo", parse_memory)?;
        let (disk_total, disk_used) = disk(&self.dir)?;
        Some(Machine {
            cpu,
            cores: std::thread::available_parallelism().map_or(1, usize::from),
            memory_used: memory_total.saturating_sub(available),
            memory_total,
            disk_used,
            disk_total,
            node_memory: read("/proc/self/status", parse_resident)?,
            uptime: read("/proc/uptime", parse_uptime)?,
        })
    }
}

fn read<T>(path: &str, parse: impl Fn(&str) -> Option<T>) -> Option<T> {
    parse(&fs::read_to_string(path).ok()?)
}

fn parse_cpu(stat: &str) -> Option<Cpu> {
    let line = stat.lines().find_map(|line| line.strip_prefix("cpu "))?;
    // User to steal. The times of guests are a part of the user ones already
    let fields = line.split_whitespace().take(8);
    let fields: Vec<u64> = fields.map(str::parse).collect::<Result<_, _>>().ok()?;
    let waiting = fields.get(3)?.checked_add(*fields.get(4)?)?;
    let total: u64 = fields.iter().sum();
    Some(Cpu {
        busy: total.saturating_sub(waiting),
        total,
    })
}

fn percent(before: Cpu, after: Cpu) -> Option<f64> {
    let total = after.total.checked_sub(before.total).filter(|t| *t > 0)?;
    let busy = after.busy.saturating_sub(before.busy).min(total);
    Some(busy as f64 * 100.0 / total as f64)
}

/// A line such as `VmRSS:  1234 kB`, in bytes.
fn kilobytes(text: &str, name: &str) -> Option<u64> {
    let line = text.lines().find_map(|line| line.strip_prefix(name))?;
    let number = line.strip_prefix(':')?.trim().strip_suffix(" kB")?;
    number.trim().parse::<u64>().ok()?.checked_mul(1024)
}

/// All memory, and what programs can still get.
fn parse_memory(meminfo: &str) -> Option<(u64, u64)> {
    let total = kilobytes(meminfo, "MemTotal")?;
    Some((total, kilobytes(meminfo, "MemAvailable")?))
}

fn parse_resident(status: &str) -> Option<u64> {
    kilobytes(status, "VmRSS")
}

fn parse_uptime(uptime: &str) -> Option<u64> {
    let seconds = uptime.split_whitespace().next()?;
    seconds.split('.').next()?.parse().ok()
}

/// Size and used part of the disk of `path`, in bytes. What only root may use
/// counts as used.
#[cfg(target_os = "linux")]
fn disk(path: &Path) -> Option<(u64, u64)> {
    let stats = rustix::fs::statvfs(path).ok()?;
    let total = stats.f_blocks.saturating_mul(stats.f_frsize);
    let free = stats.f_bavail.saturating_mul(stats.f_frsize);
    Some((total, total.saturating_sub(free)))
}

#[cfg(not(target_os = "linux"))]
fn disk(_: &Path) -> Option<(u64, u64)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processor_times_are_read() {
        let stat = "cpu  100 5 50 800 40 1 2 2 30 0\ncpu0 1 1 1 1 1 1 1 1 1 1\n";
        let cpu = parse_cpu(stat).unwrap();
        assert_eq!(
            cpu,
            Cpu {
                busy: 160,
                total: 1000
            }
        );
        let later = Cpu {
            busy: 210,
            total: 1200,
        };
        assert_eq!(percent(cpu, later), Some(25.0));
        assert_eq!(percent(cpu, cpu), None);
        assert_eq!(parse_cpu("cpu0 1 2 3 4 5"), None);
        assert_eq!(parse_cpu("cpu  1 2 x"), None);
    }

    #[test]
    fn memory_and_uptime_are_read() {
        let meminfo = "MemTotal:        2000 kB\nMemFree:  5 kB\nMemAvailable:     500 kB\n";
        assert_eq!(parse_memory(meminfo), Some((2_048_000, 512_000)));
        assert_eq!(parse_memory("MemTotal: 1 kB\n"), None);
        let status = "Name:\tkisinode\nVmPeak:\t 9 kB\nVmRSS:\t    12 kB\n";
        assert_eq!(parse_resident(status), Some(12_288));
        assert_eq!(parse_uptime("12345.67 99.00\n"), Some(12_345));
        assert_eq!(parse_uptime(""), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn this_machine_tells() {
        let machine = Sampler::new(".".into()).sample().unwrap();
        assert!(machine.memory_used <= machine.memory_total);
        assert!(machine.disk_used <= machine.disk_total && machine.disk_total > 0);
    }
}
