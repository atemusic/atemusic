//! Medición de RSS y CPU del propio proceso a partir de `/proc/self`.
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::time::Instant;

/// RSS en kB a partir del contenido de `/proc/self/statm` (segundo campo, en páginas).
pub fn parse_statm_rss_kb(statm: &str, page_kb: u64) -> Option<u64> {
    statm.split_whitespace().nth(1)?.parse::<u64>().ok().map(|p| p * page_kb)
}

/// `utime + stime` (en ticks) de `/proc/self/stat`. El nombre del proceso va entre
/// paréntesis y puede contener espacios, así que se parte tras el último `)`.
pub fn parse_stat_cpu_ticks(stat: &str) -> Option<u64> {
    let rest = &stat[stat.rfind(')')? + 1..];
    // Tras `)`: state(0) ppid(1) … utime(11) stime(12)
    let f: Vec<&str> = rest.split_whitespace().collect();
    Some(f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?)
}

/// Pares `Clave: N kB` de `/proc/self/smaps_rollup`.
pub fn parse_smaps_rollup(s: &str) -> Vec<(String, u64)> {
    s.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            let n = v.trim().strip_suffix("kB")?.trim().parse::<u64>().ok()?;
            Some((k.to_string(), n))
        })
        .collect()
}

/// Valor en kB de `clave:` en `/proc/self/status` (`RssAnon`, `RssFile`, `RssShmem`).
pub fn parse_status_kb(status: &str, key: &str) -> Option<u64> {
    status.lines().find_map(|l| {
        let v = l.strip_prefix(key)?.strip_prefix(':')?;
        v.trim().strip_suffix("kB")?.trim().parse().ok()
    })
}

/// Desglose de memoria del proceso (kB); 0 si el kernel no lo ofrece.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MemBreakdown {
    pub rss_anon: u64,
    pub rss_file: u64,
    pub rss_shmem: u64,
    pub private_dirty: u64,
}

pub fn parse_breakdown(status: &str, rollup: &str) -> MemBreakdown {
    let dirty = parse_smaps_rollup(rollup).into_iter().find(|(k, _)| k == "Private_Dirty").map_or(0, |e| e.1);
    MemBreakdown {
        rss_anon: parse_status_kb(status, "RssAnon").unwrap_or(0),
        rss_file: parse_status_kb(status, "RssFile").unwrap_or(0),
        rss_shmem: parse_status_kb(status, "RssShmem").unwrap_or(0),
        private_dirty: dirty,
    }
}

fn read_breakdown() -> MemBreakdown {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let rollup = fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
    parse_breakdown(&status, &rollup)
}

/// Las `n` mayores entradas de `/proc/self/smaps` por RSS: `(nombre, rss_kb)`.
pub fn top_smaps(smaps: &str, n: usize) -> Vec<(String, u64)> {
    let mut out: Vec<(String, u64)> = Vec::new();
    let mut cur = String::new();
    for l in smaps.lines() {
        let first = l.split_whitespace().next().unwrap_or("");
        let is_header = first.contains('-') && first.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        if is_header {
            let parts: Vec<&str> = l.split_whitespace().collect();
            let name = if parts.len() >= 6 { parts[5..].join(" ") } else { "[anon]".to_string() };
            cur = format!("{} {}", name, parts.get(1).copied().unwrap_or(""));
        } else if let Some(rest) = l.strip_prefix("Rss:") {
            if let Some(v) = rest.trim().strip_suffix("kB").and_then(|v| v.trim().parse::<u64>().ok()) {
                out.push((cur.clone(), v));
            }
        }
    }
    out.sort_by_key(|e| std::cmp::Reverse(e.1));
    out.truncate(n);
    out
}

pub struct Sampler {
    start: Instant,
    page_kb: u64,
    clk_tck: f64,
    last: Option<(Instant, u64)>,
    pub max_rss_kb: u64,
    csv: Option<std::fs::File>,
}

impl Sampler {
    pub fn new(csv_path: Option<&Path>) -> Sampler {
        // SAFETY: sysconf solo lee constantes del sistema.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as u64;
        let tck = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
        let csv = csv_path.and_then(|p| {
            let new = !p.exists();
            let mut f = fs::OpenOptions::new().create(true).append(true).open(p).ok()?;
            if new {
                let _ = writeln!(f, "t,rss_kb,cpu_pct,rss_anon_kb,rss_file_kb,rss_shmem_kb,private_dirty_kb");
            }
            Some(f)
        });
        Sampler { start: Instant::now(), page_kb: page / 1024, clk_tck: tck, last: None, max_rss_kb: 0, csv }
    }

    fn ticks() -> Option<u64> {
        parse_stat_cpu_ticks(&fs::read_to_string("/proc/self/stat").ok()?)
    }

    /// Toma una muestra; devuelve `(rss_kb, cpu_pct del intervalo)`.
    pub fn sample(&mut self) -> Option<(u64, f64)> {
        let rss = parse_statm_rss_kb(&fs::read_to_string("/proc/self/statm").ok()?, self.page_kb)?;
        let ticks = Self::ticks()?;
        let now = Instant::now();
        let cpu = match self.last {
            Some((t0, k0)) => {
                let dt = now.duration_since(t0).as_secs_f64().max(1e-3);
                (ticks.saturating_sub(k0)) as f64 / self.clk_tck / dt * 100.0
            }
            None => 0.0,
        };
        self.last = Some((now, ticks));
        self.max_rss_kb = self.max_rss_kb.max(rss);
        if let Some(f) = self.csv.as_mut() {
            let b = read_breakdown();
            let _ = writeln!(
                f,
                "{},{},{:.2},{},{},{},{}",
                self.start.elapsed().as_secs(),
                rss,
                cpu,
                b.rss_anon,
                b.rss_file,
                b.rss_shmem,
                b.private_dirty
            );
        }
        Some((rss, cpu))
    }

    /// CPU media desde el arranque del proceso muestreador (todo el tiempo de CPU del proceso).
    pub fn avg_cpu_pct(&self) -> f64 {
        let ticks = Self::ticks().unwrap_or(0) as f64 / self.clk_tck;
        ticks / self.start.elapsed().as_secs_f64().max(1e-3) * 100.0
    }

    pub fn summary(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "RSS máximo: {} kB ({:.1} MiB)", self.max_rss_kb, self.max_rss_kb as f64 / 1024.0);
        let _ = writeln!(s, "CPU media: {:.2} %", self.avg_cpu_pct());
        let b = read_breakdown();
        let _ = writeln!(
            s,
            "RssAnon: {} kB, RssFile: {} kB, RssShmem: {} kB, Private_Dirty: {} kB",
            b.rss_anon, b.rss_file, b.rss_shmem, b.private_dirty
        );
        let _ = writeln!(s, "-- smaps_rollup --");
        if let Ok(r) = fs::read_to_string("/proc/self/smaps_rollup") {
            for (k, v) in parse_smaps_rollup(&r) {
                let _ = writeln!(s, "{k:>22}: {v} kB");
            }
        }
        let _ = writeln!(s, "-- 10 mayores entradas de smaps por RSS --");
        if let Ok(m) = fs::read_to_string("/proc/self/smaps") {
            for (name, kb) in top_smaps(&m, 10) {
                let _ = writeln!(s, "{kb:>8} kB  {name}");
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statm_rss() {
        assert_eq!(parse_statm_rss_kb("100 25 10 1 0 50 0", 4), Some(100));
        assert_eq!(parse_statm_rss_kb("x", 4), None);
    }

    #[test]
    fn stat_ticks_with_spaces_in_name() {
        let stat = "123 (atemusic spike) S 1 2 3 4 5 6 7 8 9 10 300 40 0 0 20 0 5 0 1";
        assert_eq!(parse_stat_cpu_ticks(stat), Some(340));
    }

    #[test]
    fn breakdown_from_status_and_rollup() {
        let st = "Name:\tx\nRssAnon:\t    100 kB\nRssFile:\t     50 kB\nRssShmem:\t      7 kB\n";
        let ro = "Rss: 9 kB\nPrivate_Dirty:      33 kB\n";
        assert_eq!(parse_breakdown(st, ro), MemBreakdown { rss_anon: 100, rss_file: 50, rss_shmem: 7, private_dirty: 33 });
        assert_eq!(parse_breakdown("", ""), MemBreakdown::default());
    }

    #[test]
    fn rollup() {
        let r = "00400000-ffff r-xp 0 0 0 [rollup]\nRss:                1234 kB\nPss:  1000 kB\n";
        let v = parse_smaps_rollup(r);
        assert_eq!(v, vec![("Rss".to_string(), 1234), ("Pss".to_string(), 1000)]);
    }

    #[test]
    fn smaps_top_sorted() {
        let m = "55d0-55e0 r-xp 00000000 08:01 12 /usr/lib/libfoo.so\nSize: 8 kB\nRss: 5 kB\n\
7f00-7f10 rw-p 00000000 00:00 0 \nSize: 8 kB\nRss: 90 kB\n\
7f20-7f30 r--p 00000000 08:01 13 /opt/cdm/libwidevinecdm.so\nRss: 40 kB\n";
        let t = top_smaps(m, 2);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].1, 90);
        assert!(t[0].0.contains("[anon]"));
        assert!(t[1].0.contains("libwidevinecdm.so"));
    }

    #[test]
    fn sampler_reads_own_process() {
        let mut s = Sampler::new(None);
        let (rss, _) = s.sample().expect("lee /proc/self");
        assert!(rss > 0);
        assert!(s.summary().contains("RSS máximo"));
    }
}
